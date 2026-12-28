// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

use super::*;
use gomuks_client::*;
use serde_json::json;
use std::collections::HashMap;

fn sample_sync() -> SyncComplete {
    let mut rooms = HashMap::new();
    let sync_room = SyncRoom {
        meta: Some(RoomMeta {
            room_id: "!r1:ex".into(),
            name: Some("Alice".into()),
            dm_user_id: Some("@whatsapp_15550101:ex".into()),
            sorting_timestamp: 1735000005000,
            unread_notifications: 1,
            preview_event_rowid: 10,
            ..Default::default()
        }),
        events: vec![
            serde_json::from_value(json!({
                "rowid": 10,
                "room_id": "!r1:ex",
                "event_id": "$e1",
                "sender": "@whatsapp_15550101:ex",
                "type": "m.room.message",
                "timestamp": 1735000001000i64,
                "content": { "msgtype": "m.text", "body": "original" },
                "last_edit_rowid": 11,
                "reactions": { "🔥": 2, "👎": 0 },
                "own_reactions": { "🔥": ["$react1"] }
            }))
            .unwrap(),
            serde_json::from_value(json!({
                "rowid": 11,
                "room_id": "!r1:ex",
                "event_id": "$e1_edit",
                "sender": "@whatsapp_15550101:ex",
                "type": "m.room.message",
                "timestamp": 1735000005000i64,
                "relation_type": "m.replace",
                "relates_to": "$e1",
                "content": {
                    "msgtype": "m.text",
                    "body": "* edited body",
                    "m.new_content": { "msgtype": "m.text", "body": "edited body" }
                }
            }))
            .unwrap(),
        ],
        timeline: vec![
            TimelineTuple { timeline_rowid: 1, event_rowid: 10 },
            TimelineTuple { timeline_rowid: 2, event_rowid: 11 },
        ],
        ..Default::default()
    };
    rooms.insert("!r1:ex".into(), sync_room);

    SyncComplete {
        clear_state: true,
        rooms,
        ..Default::default()
    }
}

#[test]
fn sync_resolves_edits_reactions_and_whatsapp_bridge() {
    let mut st = ChatState::default();
    st.client_state.user_id = "@me:ex".into();
    st.apply_sync_complete(sample_sync());

    let rows = st.visible_sidebar_rooms();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].bridge, Some(BridgeKind::WhatsApp));
    assert!(rows[0].is_dm);
    assert_eq!(rows[0].preview, "edited body");

    let room = st.rooms.get("!r1:ex").unwrap();
    // Edit event $e1_edit is folded into $e1, not duplicated
    assert_eq!(room.projected.len(), 1);
    let msg = &room.projected[0];
    assert_eq!(msg.body, "edited body");
    assert!(msg.is_edited);
    // Zero-count reaction 👎 filtered out
    assert_eq!(msg.reactions.len(), 1);
    assert_eq!(msg.reactions[0].key, "🔥");
    assert_eq!(msg.reactions[0].own_event_id.as_deref(), Some("$react1"));
}

#[test]
fn paginate_prepends_in_chronological_order() {
    let mut st = ChatState::default();
    st.apply_sync_complete(sample_sync());

    let older: MatrixEvent = serde_json::from_value(json!({
        "rowid": 5,
        "timeline_rowid": -2,
        "room_id": "!r1:ex",
        "event_id": "$e0",
        "sender": "@me:ex",
        "type": "m.room.message",
        "timestamp": 1734999990000i64,
        "content": { "msgtype": "m.text", "body": "earlier message" }
    }))
    .unwrap();

    st.apply_paginate(
        "!r1:ex",
        PaginateResponse {
            events: vec![older],
            has_more: false,
            ..Default::default()
        },
    );

    let room = st.rooms.get("!r1:ex").unwrap();
    assert_eq!(room.projected.len(), 2);
    assert_eq!(room.projected[0].event_id, "$e0");
    assert_eq!(room.projected[1].event_id, "$e1");
    assert!(!room.has_more_history);
}

#[test]
fn quick_switcher_fuzzy_matches() {
    let mut st = ChatState::default();
    st.apply_sync_complete(sample_sync());
    st.switcher.query = "alc".into();
    let hits = st.quick_switcher_matches();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].room_id, "!r1:ex");
}

#[test]
fn encrypted_image_extracts_caption_and_v2_keys() {
    let mut st = ChatState::default();
    st.client_state.user_id = "@me:ex".into();
    let ev: MatrixEvent = serde_json::from_value(json!({
        "rowid": 24984,
        "timeline_rowid": 1,
        "room_id": "!img:ex",
        "event_id": "$img1",
        "sender": "@bob:ex",
        "type": "m.room.encrypted",
        "decrypted_type": "m.room.message",
        "timestamp": 1735000010000i64,
        "decrypted": {
            "msgtype": "m.image",
            "body": "new build screenshot",
            "filename": "screenshot.png",
            "file": {
                "url": "mxc://matrix.example.org/AbCdEf1234567890",
                "v": "v2",
                "key": { "k": "secretkey" },
                "iv": "secretiv",
                "hashes": { "sha256": "secrethash" }
            },
            "info": { "w": 1898, "h": 1692, "mimetype": "image/png", "size": 283634 }
        }
    }))
    .unwrap();
    let mut rooms = HashMap::new();
    rooms.insert(
        "!img:ex".into(),
        SyncRoom {
            meta: Some(RoomMeta {
                room_id: "!img:ex".into(),
                name: Some("Bob".into()),
                ..Default::default()
            }),
            timeline: vec![TimelineTuple {
                timeline_rowid: 1,
                event_rowid: 24984,
            }],
            events: vec![ev],
            ..Default::default()
        },
    );
    st.apply_sync_complete(SyncComplete {
        clear_state: true,
        rooms,
        ..Default::default()
    });
    let msg = &st.rooms["!img:ex"].projected[0];
    assert_eq!(msg.kind, MessageKind::Image);
    assert_eq!(msg.media_caption.as_deref(), Some("new build screenshot"));
    assert_eq!(msg.media_filename.as_deref(), Some("screenshot.png"));
    assert!(msg.media_encrypted);
    assert_eq!(msg.media_keys.as_ref().unwrap().key, "secretkey");
}

#[test]
fn poll_votes_and_receipts_project_cleanly() {
    let mut st = ChatState::default();
    st.client_state.user_id = "@me:ex".into();
    let mut receipts = HashMap::new();
    receipts.insert(
        "$poll1".into(),
        vec![
            Receipt {
                user_id: "@alice:ex".into(),
                receipt_type: "m.read".into(),
                thread_id: String::new(),
                event_id: "$poll1".into(),
                timestamp: 1735000080000,
            },
            Receipt {
                user_id: "@bob:ex".into(),
                receipt_type: "m.read".into(),
                thread_id: String::new(),
                event_id: "$poll1".into(),
                timestamp: 1735000090000,
            },
        ],
    );
    let mut rooms = HashMap::new();
    rooms.insert(
        "!p:ex".into(),
        SyncRoom {
            meta: Some(RoomMeta {
                room_id: "!p:ex".into(),
                name: Some("Team".into()),
                ..Default::default()
            }),
            timeline: vec![
                TimelineTuple { timeline_rowid: 1, event_rowid: 1 },
                TimelineTuple { timeline_rowid: 2, event_rowid: 2 },
            ],
            events: vec![
                serde_json::from_value(json!({
                    "rowid": 1,
                    "timeline_rowid": 1,
                    "room_id": "!p:ex",
                    "event_id": "$poll1",
                    "sender": "@alice:ex",
                    "type": "org.matrix.msc3381.poll.start",
                    "timestamp": 1735000001000i64,
                    "content": {
                        "org.matrix.msc3381.poll.start": {
                            "question": { "org.matrix.msc1767.text": "Lunch?" },
                            "answers": [
                                { "id": "a1", "org.matrix.msc1767.text": "Sushi" },
                                { "id": "a2", "org.matrix.msc1767.text": "Tacos" }
                            ]
                        }
                    }
                }))
                .unwrap(),
                serde_json::from_value(json!({
                    "rowid": 2,
                    "timeline_rowid": 2,
                    "room_id": "!p:ex",
                    "event_id": "$vote1",
                    "sender": "@me:ex",
                    "type": "org.matrix.msc3381.poll.response",
                    "timestamp": 1735000002000i64,
                    "content": {
                        "m.relates_to": { "rel_type": "m.reference", "event_id": "$poll1" },
                        "org.matrix.msc3381.poll.response": { "answers": ["a2"] }
                    }
                }))
                .unwrap(),
            ],
            receipts,
            ..Default::default()
        },
    );
    st.apply_sync_complete(SyncComplete {
        clear_state: true,
        rooms,
        ..Default::default()
    });
    let room = &st.rooms["!p:ex"];
    assert_eq!(room.projected.len(), 1);
    let msg = &room.projected[0];
    assert_eq!(msg.kind, MessageKind::Poll);
    let poll = msg.poll.as_ref().unwrap();
    assert_eq!(poll.total_votes, 1);
    assert!(poll.answers[1].own_voted);
    assert_eq!(msg.read_by.len(), 1);
    assert_eq!(msg.read_by[0].user_id, "@bob:ex");
}

#[test]
fn element_custom_folders_parse_group_collapse_and_roundtrip() {
    let mut st = ChatState::default();
    let mut account_data = HashMap::new();
    account_data.insert(
        "im.vector.web.settings".into(),
        AccountDataEvent {
            event_type: "im.vector.web.settings".into(),
            content: json!({
                "breadcrumbs": true,
                "RoomList.CustomSectionData": {
                    "element.io.section.work": {
                        "tag": "element.io.section.work",
                        "name": "Work",
                        "spaceId": "home-space"
                    }
                },
                "RoomList.OrderedCustomSections": ["element.io.section.work", "chats"]
            }),
            ..Default::default()
        },
    );
    let mut r1_ad = HashMap::new();
    r1_ad.insert(
        "m.tag".into(),
        AccountDataEvent {
            event_type: "m.tag".into(),
            content: json!({ "tags": { "element.io.section.work": {} } }),
            ..Default::default()
        },
    );
    let mut rooms = HashMap::new();
    rooms.insert(
        "!work1:ex".into(),
        SyncRoom {
            meta: Some(RoomMeta {
                room_id: "!work1:ex".into(),
                name: Some("Bob".into()),
                sorting_timestamp: 200,
                ..Default::default()
            }),
            account_data: r1_ad,
            ..Default::default()
        },
    );
    rooms.insert(
        "!other1:ex".into(),
        SyncRoom {
            meta: Some(RoomMeta {
                room_id: "!other1:ex".into(),
                name: Some("Random".into()),
                sorting_timestamp: 100,
                ..Default::default()
            }),
            ..Default::default()
        },
    );
    st.apply_sync_complete(SyncComplete {
        clear_state: true,
        account_data,
        rooms,
        ..Default::default()
    });

    assert_eq!(st.custom_folders.len(), 1);
    assert_eq!(st.custom_folders[0].name, "Work");

    // Expanded: Work header + Bob + Chats header + Random = 4 entries
    let entries = st.visible_sidebar_entries();
    assert_eq!(entries.len(), 4);

    // Collapse Work: Work header + Chats header + Random = 3 entries
    st.collapsed_folders.insert("element.io.section.work".into());
    let collapsed = st.visible_sidebar_entries();
    assert_eq!(collapsed.len(), 3);

    // Roundtrip preserves Element's other settings (`breadcrumbs: true`)
    let saved = st.build_element_web_settings_payload();
    assert_eq!(saved["breadcrumbs"], json!(true));
    assert_eq!(
        saved["RoomList.CustomSectionData"]["element.io.section.work"]["name"],
        json!("Work")
    );
}

#[test]
fn whatsapp_bot_detection_excludes_bridged_portal_rooms_and_fixes_initials() {
    let mut st = ChatState::default();
    let mut rooms = HashMap::new();
    // Normal bridged WhatsApp DM that contains @whatsappbot: in members!
    rooms.insert(
        "!wa_dm:ex".into(),
        SyncRoom {
            meta: Some(RoomMeta {
                room_id: "!wa_dm:ex".into(),
                name: Some("Kai (WA)".into()),
                dm_user_id: Some("@whatsapp_15550199:ex".into()),
                sorting_timestamp: 500,
                ..Default::default()
            }),
            events: vec![serde_json::from_value(json!({
                "rowid": 1,
                "room_id": "!wa_dm:ex",
                "event_id": "$m1",
                "sender": "@whatsappbot:ex",
                "type": "m.room.member",
                "state_key": "@whatsappbot:ex",
                "timestamp": 100,
                "content": { "membership": "join", "displayname": "WhatsApp bridge bot" }
            }))
            .unwrap()],
            ..Default::default()
        },
    );
    // Actual WhatsApp bridge management bot DM
    rooms.insert(
        "!wa_bot:ex".into(),
        SyncRoom {
            meta: Some(RoomMeta {
                room_id: "!wa_bot:ex".into(),
                name: Some("WhatsApp bridge bot".into()),
                dm_user_id: Some("@whatsappbot:ex".into()),
                sorting_timestamp: 400,
                ..Default::default()
            }),
            ..Default::default()
        },
    );
    st.apply_sync_complete(SyncComplete {
        clear_state: true,
        rooms,
        ..Default::default()
    });

    let portal = st.rooms.get("!wa_dm:ex").unwrap();
    assert_eq!(portal.bridge, Some(BridgeKind::WhatsApp));
    assert!(
        !portal.is_whatsapp_bot_room(),
        "regular WhatsApp portal DMs must not trigger the !wa bot command bar"
    );
    let bot = st.rooms.get("!wa_bot:ex").unwrap();
    assert!(bot.is_whatsapp_bot_room());

    assert_eq!(initials_for("Kai (WA)"), "KA");
    assert_eq!(
        strip_bridge_suffix("Jane Doe (WA)", Some(&BridgeKind::WhatsApp)),
        "Jane Doe"
    );
}

#[test]
fn detects_msc4553_and_legacy_forwarded_messages() {
    let mut st = ChatState::default();
    let mut rooms = HashMap::new();
    rooms.insert(
        "!fwd:ex".into(),
        SyncRoom {
            meta: Some(RoomMeta {
                room_id: "!fwd:ex".into(),
                name: Some("Forward Test".into()),
                ..Default::default()
            }),
            timeline: vec![
                TimelineTuple { timeline_rowid: 1, event_rowid: 1 },
                TimelineTuple { timeline_rowid: 2, event_rowid: 2 },
                TimelineTuple { timeline_rowid: 3, event_rowid: 3 },
            ],
            events: vec![
                serde_json::from_value(json!({
                    "rowid": 1,
                    "timeline_rowid": 1,
                    "room_id": "!fwd:ex",
                    "event_id": "$f1",
                    "sender": "@whatsapp_1:ex",
                    "type": "m.room.message",
                    "timestamp": 1735000001000i64,
                    "content": {
                        "msgtype": "m.text",
                        "body": "Forwarded via MSC4553 object",
                        "org.matrix.msc4553.forwarded": { "sender": "@alice:ex" }
                    }
                }))
                .unwrap(),
                serde_json::from_value(json!({
                    "rowid": 2,
                    "timeline_rowid": 2,
                    "room_id": "!fwd:ex",
                    "event_id": "$f2",
                    "sender": "@whatsapp_1:ex",
                    "type": "m.room.message",
                    "timestamp": 1735000002000i64,
                    "content": {
                        "msgtype": "m.text",
                        "body": "Forwarded via stable bool",
                        "m.forwarded": true
                    }
                }))
                .unwrap(),
                serde_json::from_value(json!({
                    "rowid": 3,
                    "timeline_rowid": 3,
                    "room_id": "!fwd:ex",
                    "event_id": "$f3",
                    "sender": "@whatsapp_1:ex",
                    "type": "m.room.message",
                    "timestamp": 1735000003000i64,
                    "content": {
                        "msgtype": "m.text",
                        "body": "Not forwarded",
                        "org.matrix.msc4553.forwarded": false
                    }
                }))
                .unwrap(),
            ],
            ..Default::default()
        },
    );
    st.apply_sync_complete(SyncComplete {
        clear_state: true,
        rooms,
        ..Default::default()
    });
    let proj = &st.rooms["!fwd:ex"].projected;
    assert_eq!(proj.len(), 3);
    assert!(proj[0].is_forwarded);
    assert!(proj[1].is_forwarded);
    assert!(!proj[2].is_forwarded);
}

#[test]
fn detects_multi_account_whatsapp_spaces_and_group_inheritance() {
    let mut st = ChatState::default();
    let mut rooms = HashMap::new();
    for (sid, name) in [("!sp_a:ex", "Personal"), ("!sp_b:ex", "Work")] {
        rooms.insert(
            sid.into(),
            SyncRoom {
                meta: Some(RoomMeta {
                    room_id: sid.into(),
                    name: Some(name.into()),
                    creation_content: Some(CreationContent {
                        room_type: Some("m.space".into()),
                        ..Default::default()
                    }),
                    ..Default::default()
                }),
                ..Default::default()
            },
        );
    }
    // DM in Account A, DM in Account B, plus a group chat in A whose `m.bridge` hasn't loaded yet
    rooms.insert(
        "!dm_a:ex".into(),
        SyncRoom {
            meta: Some(RoomMeta {
                room_id: "!dm_a:ex".into(),
                name: Some("Friend A".into()),
                dm_user_id: Some("@whatsapp_15550111:ex".into()),
                sorting_timestamp: 300,
                ..Default::default()
            }),
            ..Default::default()
        },
    );
    rooms.insert(
        "!grp_a:ex".into(),
        SyncRoom {
            meta: Some(RoomMeta {
                room_id: "!grp_a:ex".into(),
                name: Some("Family Group".into()),
                sorting_timestamp: 250,
                ..Default::default()
            }),
            ..Default::default()
        },
    );
    rooms.insert(
        "!dm_b:ex".into(),
        SyncRoom {
            meta: Some(RoomMeta {
                room_id: "!dm_b:ex".into(),
                name: Some("Friend B".into()),
                dm_user_id: Some("@whatsapp_15550122:ex".into()),
                sorting_timestamp: 200,
                ..Default::default()
            }),
            ..Default::default()
        },
    );
    let mut space_edges = HashMap::new();
    space_edges.insert(
        "!sp_a:ex".into(),
        vec![
            SpaceEdge { child_id: "!dm_a:ex".into(), ..Default::default() },
            SpaceEdge { child_id: "!grp_a:ex".into(), ..Default::default() },
        ],
    );
    space_edges.insert(
        "!sp_b:ex".into(),
        vec![SpaceEdge { child_id: "!dm_b:ex".into(), ..Default::default() }],
    );
    st.apply_sync_complete(SyncComplete {
        clear_state: true,
        rooms,
        space_edges,
        top_level_spaces: Some(vec!["!sp_a:ex".into(), "!sp_b:ex".into()]),
        ..Default::default()
    });

    let rows = st.visible_sidebar_rooms();
    let dm_a = rows.iter().find(|r| r.room_id == "!dm_a:ex").unwrap();
    let grp_a = rows.iter().find(|r| r.room_id == "!grp_a:ex").unwrap();
    let dm_b = rows.iter().find(|r| r.room_id == "!dm_b:ex").unwrap();

    assert_eq!(dm_a.bridge, Some(BridgeKind::WhatsApp));
    assert_eq!(dm_a.bridge_account.as_ref().unwrap().label, "Personal");
    assert_eq!(dm_a.bridge_account.as_ref().unwrap().account_count, 2);

    // Group chat inherits WhatsApp + Personal account from its parent space
    assert_eq!(grp_a.bridge, Some(BridgeKind::WhatsApp));
    assert_eq!(grp_a.bridge_account.as_ref().unwrap().label, "Personal");

    assert_eq!(dm_b.bridge, Some(BridgeKind::WhatsApp));
    assert_eq!(dm_b.bridge_account.as_ref().unwrap().label, "Work");
    assert_ne!(
        dm_a.bridge_account.as_ref().unwrap().account_index,
        dm_b.bridge_account.as_ref().unwrap().account_index
    );
}

#[test]
fn unread_read_lifecycle_clears_reliably_and_ignores_stale_sync() {
    let mut st = ChatState::default();
    st.client_state.user_id = "@me:ex".into();

    // 1. Unopened room with unread notification and preview_event_rowid (empty timeline)
    let mut rooms = HashMap::new();
    rooms.insert(
        "!alerts:ex".into(),
        SyncRoom {
            meta: Some(RoomMeta {
                room_id: "!alerts:ex".into(),
                name: Some("Server Alerts".into()),
                preview_event_rowid: 100,
                unread_notifications: 1,
                unread_messages: 1,
                marked_unread: true,
                sorting_timestamp: 1000,
                ..Default::default()
            }),
            events: vec![serde_json::from_value(json!({
                "rowid": 100,
                "room_id": "!alerts:ex",
                "event_id": "$ev100",
                "sender": "@bot:ex",
                "type": "m.room.message",
                "timestamp": 1000i64,
                "content": { "msgtype": "m.text", "body": "Recovered ok" }
            }))
            .unwrap()],
            ..Default::default()
        },
    );
    st.apply_sync_complete(SyncComplete {
        clear_state: true,
        rooms,
        ..Default::default()
    });

    let r = &st.rooms["!alerts:ex"];
    assert_eq!(r.latest_event_id(), Some("$ev100"));
    assert!(r.has_any_unread());
    assert_eq!(st.total_unread_notifications(), 1);

    // 2. Local mark-read clears all unread flags immediately
    let (had_mu, had_famedly) = st.mark_room_read_local("!alerts:ex", Some("$ev100"));
    assert!(had_mu);
    assert!(!had_famedly);
    assert!(!st.rooms["!alerts:ex"].has_any_unread());
    assert_eq!(st.total_unread_notifications(), 0);

    // 3. Stale in-flight sync for the SAME event_id must NOT resurrect the unread badge
    let mut stale_rooms = HashMap::new();
    stale_rooms.insert(
        "!alerts:ex".into(),
        SyncRoom {
            meta: Some(RoomMeta {
                room_id: "!alerts:ex".into(),
                name: Some("Server Alerts".into()),
                preview_event_rowid: 100,
                unread_notifications: 1,
                unread_messages: 1,
                sorting_timestamp: 1000,
                ..Default::default()
            }),
            ..Default::default()
        },
    );
    st.apply_sync_complete(SyncComplete {
        rooms: stale_rooms,
        ..Default::default()
    });
    assert!(!st.rooms["!alerts:ex"].has_any_unread());

    // 4. Genuine NEW incoming event DOES restore unread cleanly
    let mut fresh_rooms = HashMap::new();
    fresh_rooms.insert(
        "!alerts:ex".into(),
        SyncRoom {
            meta: Some(RoomMeta {
                room_id: "!alerts:ex".into(),
                name: Some("Server Alerts".into()),
                preview_event_rowid: 101,
                unread_notifications: 1,
                unread_messages: 1,
                sorting_timestamp: 2000,
                ..Default::default()
            }),
            events: vec![serde_json::from_value(json!({
                "rowid": 101,
                "room_id": "!alerts:ex",
                "event_id": "$ev101",
                "sender": "@bot:ex",
                "type": "m.room.message",
                "timestamp": 2000i64,
                "content": { "msgtype": "m.text", "body": "New alert" }
            }))
            .unwrap()],
            timeline: vec![TimelineTuple {
                timeline_rowid: 2,
                event_rowid: 101,
            }],
            ..Default::default()
        },
    );
    st.apply_sync_complete(SyncComplete {
        rooms: fresh_rooms,
        ..Default::default()
    });
    assert!(st.rooms["!alerts:ex"].has_any_unread());

    // 5. Own read receipt arriving WITHOUT meta clears unread cleanly
    let mut receipt_rooms = HashMap::new();
    let mut recs = HashMap::new();
    recs.insert(
        "$ev101".into(),
        vec![Receipt {
            user_id: "@me:ex".into(),
            receipt_type: "m.read".into(),
            thread_id: String::new(),
            event_id: "$ev101".into(),
            timestamp: 2050,
        }],
    );
    receipt_rooms.insert(
        "!alerts:ex".into(),
        SyncRoom {
            receipts: recs,
            ..Default::default()
        },
    );
    st.apply_sync_complete(SyncComplete {
        rooms: receipt_rooms,
        ..Default::default()
    });
    assert!(!st.rooms["!alerts:ex"].has_any_unread());
}

#[test]
fn override_mutes_only_true_mutes_and_unread_first_sorting_works() {
    let mut st = ChatState::default();
    st.client_state.user_id = "@me:ex".into();
    st.initialized = true;
    st.window_focused = false;

    let mut account_data = HashMap::new();
    account_data.insert(
        "m.push_rules".into(),
        AccountDataEvent {
            event_type: "m.push_rules".into(),
            content: json!({
                "global": {
                    "override": [
                        {
                            "rule_id": "!muted_grp:ex",
                            "enabled": true,
                            "actions": [],
                            "conditions": [{ "kind": "event_match", "key": "room_id", "pattern": "!muted_grp:ex" }]
                        }
                    ],
                    "room": [
                        {
                            "rule_id": "!dm_peer:ex",
                            "enabled": true,
                            "actions": []
                        }
                    ]
                }
            }),
            ..Default::default()
        },
    );

    let mut rooms = HashMap::new();
    // Newer READ room (ts = 5000)
    rooms.insert(
        "!read_new:ex".into(),
        SyncRoom {
            meta: Some(RoomMeta {
                room_id: "!read_new:ex".into(),
                name: Some("Alpha Read".into()),
                sorting_timestamp: 5000,
                ..Default::default()
            }),
            ..Default::default()
        },
    );
    // Older UNREAD DM that only has global.room push rule (ts = 2000)
    rooms.insert(
        "!dm_peer:ex".into(),
        SyncRoom {
            meta: Some(RoomMeta {
                room_id: "!dm_peer:ex".into(),
                name: Some("Zoe".into()),
                dm_user_id: Some("@whatsapp_1:ex".into()),
                sorting_timestamp: 2000,
                unread_messages: 1,
                unread_notifications: 0,
                ..Default::default()
            }),
            timeline: vec![TimelineTuple {
                timeline_rowid: 1,
                event_rowid: 10,
            }],
            events: vec![serde_json::from_value(json!({
                "rowid": 10,
                "timeline_rowid": 1,
                "room_id": "!dm_peer:ex",
                "event_id": "$peer1",
                "sender": "@whatsapp_1:ex",
                "type": "m.room.message",
                "timestamp": 2000i64,
                "content": { "msgtype": "m.text", "body": "Thanks a lot!" }
            }))
            .unwrap()],
            ..Default::default()
        },
    );
    // Truly muted group (global.override) with passive unread_messages = 3 (ts = 4000)
    rooms.insert(
        "!muted_grp:ex".into(),
        SyncRoom {
            meta: Some(RoomMeta {
                room_id: "!muted_grp:ex".into(),
                name: Some("Noisy Group".into()),
                sorting_timestamp: 4000,
                unread_messages: 3,
                ..Default::default()
            }),
            ..Default::default()
        },
    );

    let alerts_initial = st.apply_sync_complete(SyncComplete {
        clear_state: true,
        account_data,
        rooms,
        ..Default::default()
    });

    // Initial/reconnect sync (`clear_state: true`) must NOT cause a DM notification storm!
    assert!(alerts_initial.is_empty());

    // global.override mutes !muted_grp:ex, while global.room does NOT mute !dm_peer:ex
    assert!(st.rooms["!muted_grp:ex"].is_muted);
    assert!(!st.rooms["!dm_peer:ex"].is_muted);
    // Passive unread on truly muted group does NOT inflate badge count
    assert_eq!(st.total_unread_notifications(), 1);

    // Live incremental sync (`clear_state: false`) on non-muted DM DOES fire desktop alert
    let mut live_rooms = HashMap::new();
    live_rooms.insert(
        "!dm_peer:ex".into(),
        SyncRoom {
            meta: Some(RoomMeta {
                room_id: "!dm_peer:ex".into(),
                name: Some("Zoe".into()),
                dm_user_id: Some("@whatsapp_1:ex".into()),
                sorting_timestamp: 2100,
                unread_messages: 2,
                unread_notifications: 0,
                ..Default::default()
            }),
            timeline: vec![TimelineTuple {
                timeline_rowid: 2,
                event_rowid: 11,
            }],
            events: vec![serde_json::from_value(json!({
                "rowid": 11,
                "timeline_rowid": 2,
                "room_id": "!dm_peer:ex",
                "event_id": "$peer2",
                "sender": "@whatsapp_1:ex",
                "type": "m.room.message",
                "timestamp": 2100i64,
                "content": { "msgtype": "m.text", "body": "Live ping!" }
            }))
            .unwrap()],
            ..Default::default()
        },
    );
    let live_alerts = st.apply_sync_complete(SyncComplete {
        clear_state: false,
        rooms: live_rooms,
        ..Default::default()
    });
    assert_eq!(live_alerts.len(), 1);
    assert_eq!(live_alerts[0].room_id, "!dm_peer:ex");

    // Marking a normal room read must NOT swallow a later remote "Mark as Unread" from another device
    let (had_mu, _) = st.mark_room_read_local("!read_new:ex", None);
    assert!(!had_mu);
    let mut remote_unread = HashMap::new();
    let mut remote_ad = HashMap::new();
    remote_ad.insert(
        "m.marked_unread".into(),
        AccountDataEvent {
            event_type: "m.marked_unread".into(),
            content: json!({ "unread": true }),
            ..Default::default()
        },
    );
    remote_unread.insert(
        "!read_new:ex".into(),
        SyncRoom {
            account_data: remote_ad,
            ..Default::default()
        },
    );
    st.apply_sync_complete(SyncComplete {
        clear_state: false,
        rooms: remote_unread,
        ..Default::default()
    });
    assert!(st.rooms["!read_new:ex"].meta.marked_unread);
    // Clear it back so sort order checks below match the original scenario
    st.mark_room_read_local("!read_new:ex", None);

    // Default sort = UnreadFirst: Zoe (unread, ts=2100) floats ABOVE Alpha Read (read, ts=5000)!
    let ordered = st.visible_sidebar_rooms();
    assert_eq!(ordered[0].room_id, "!dm_peer:ex");
    assert_eq!(ordered[1].room_id, "!read_new:ex");
    assert_eq!(ordered[2].room_id, "!muted_grp:ex");

    // Explicitly marking even a MUTED group as unread makes it float & show badge
    st.set_room_marked_unread_local("!muted_grp:ex", true);
    assert!(st.rooms["!muted_grp:ex"].has_badge_unread());
    let ordered2 = st.visible_sidebar_rooms();
    assert_eq!(ordered2[0].room_id, "!muted_grp:ex"); // unread + ts=4000 > Zoe ts=2100
    assert_eq!(ordered2[1].room_id, "!dm_peer:ex");
    assert_eq!(ordered2[2].room_id, "!read_new:ex");

    // Switching to RecentActivity puts Alpha Read (ts=5000) back on top
    st.sidebar_sort = SidebarSortOrder::RecentActivity;
    let ordered_recent = st.visible_sidebar_rooms();
    assert_eq!(ordered_recent[0].room_id, "!read_new:ex");

    // Switching to Alphabetical sorts A -> Z
    st.sidebar_sort = SidebarSortOrder::Alphabetical;
    let ordered_alpha = st.visible_sidebar_rooms();
    assert_eq!(ordered_alpha[0].room_id, "!read_new:ex"); // Alpha Read
    assert_eq!(ordered_alpha[1].room_id, "!muted_grp:ex"); // Noisy Group
    assert_eq!(ordered_alpha[2].room_id, "!dm_peer:ex"); // Zoe
}

#[test]
fn sidebar_preview_reaction_tracks_latest_reactions_and_clears_on_new_message() {
    let mut st = ChatState::default();
    st.client_state.user_id = "@me:ex".into();

    // 1. Cold-start unhydrated DM where the other person reacted ❤️ to our latest message
    let mut rooms = HashMap::new();
    rooms.insert(
        "!dm:ex".into(),
        SyncRoom {
            meta: Some(RoomMeta {
                room_id: "!dm:ex".into(),
                name: Some("Alice".into()),
                dm_user_id: Some("@alice:ex".into()),
                preview_event_rowid: 20,
                sorting_timestamp: 2000,
                ..Default::default()
            }),
            events: vec![
                serde_json::from_value(json!({
                    "rowid": 10,
                    "timeline_rowid": 1,
                    "room_id": "!dm:ex",
                    "event_id": "$older",
                    "sender": "@me:ex",
                    "type": "m.room.message",
                    "timestamp": 1000i64,
                    "content": { "msgtype": "m.text", "body": "Earlier message" }
                }))
                .unwrap(),
                serde_json::from_value(json!({
                    "rowid": 20,
                    "timeline_rowid": 2,
                    "room_id": "!dm:ex",
                    "event_id": "$latest",
                    "sender": "@me:ex",
                    "type": "m.room.message",
                    "timestamp": 2000i64,
                    "content": { "msgtype": "m.text", "body": "Glad to help!" },
                    "reactions": { "❤️": 1 },
                    "own_reactions": {}
                }))
                .unwrap(),
            ],
            timeline: vec![
                TimelineTuple { timeline_rowid: 1, event_rowid: 10 },
                TimelineTuple { timeline_rowid: 2, event_rowid: 20 },
            ],
            ..Default::default()
        },
    );
    st.apply_sync_complete(SyncComplete {
        clear_state: true,
        rooms,
        ..Default::default()
    });

    let row = &st.visible_sidebar_rooms()[0];
    let rxn = row.preview_reaction.as_ref().expect("expected aggregated preview reaction");
    assert_eq!(rxn.emoji, "❤️");
    assert!(rxn.from_other);
    assert_eq!(rxn.target_preview, None);

    // 2. Live `m.reaction` arriving on an OLDER message newer than $latest surfaces that message's snippet
    let mut live_rxn_rooms = HashMap::new();
    live_rxn_rooms.insert(
        "!dm:ex".into(),
        SyncRoom {
            events: vec![serde_json::from_value(json!({
                "rowid": 25,
                "room_id": "!dm:ex",
                "event_id": "$rxn_older",
                "sender": "@alice:ex",
                "type": "m.reaction",
                "timestamp": 2500i64,
                "relates_to": "$older",
                "relation_type": "m.annotation",
                "content": {
                    "m.relates_to": {
                        "rel_type": "m.annotation",
                        "event_id": "$older",
                        "key": "🔥"
                    }
                }
            }))
            .unwrap()],
            ..Default::default()
        },
    );
    st.apply_sync_complete(SyncComplete {
        rooms: live_rxn_rooms,
        ..Default::default()
    });
    let row2 = &st.visible_sidebar_rooms()[0];
    let rxn2 = row2.preview_reaction.as_ref().expect("expected live reaction on older msg");
    assert_eq!(rxn2.emoji, "🔥");
    assert!(rxn2.from_other);
    assert_eq!(rxn2.target_preview.as_deref(), Some("Earlier message"));

    // 3. A brand-new message arriving AFTER the reaction clears preview_reaction cleanly
    let mut new_msg_rooms = HashMap::new();
    new_msg_rooms.insert(
        "!dm:ex".into(),
        SyncRoom {
            meta: Some(RoomMeta {
                room_id: "!dm:ex".into(),
                name: Some("Alice".into()),
                dm_user_id: Some("@alice:ex".into()),
                preview_event_rowid: 30,
                sorting_timestamp: 3000,
                ..Default::default()
            }),
            events: vec![serde_json::from_value(json!({
                "rowid": 30,
                "timeline_rowid": 3,
                "room_id": "!dm:ex",
                "event_id": "$newest",
                "sender": "@alice:ex",
                "type": "m.room.message",
                "timestamp": 3000i64,
                "content": { "msgtype": "m.text", "body": "See you tomorrow" }
            }))
            .unwrap()],
            timeline: vec![TimelineTuple { timeline_rowid: 3, event_rowid: 30 }],
            ..Default::default()
        },
    );
    st.apply_sync_complete(SyncComplete {
        rooms: new_msg_rooms,
        ..Default::default()
    });
    let row3 = &st.visible_sidebar_rooms()[0];
    assert_eq!(row3.preview, "See you tomorrow");
    assert_eq!(row3.preview_reaction, None);
}

#[test]
fn bridge_bot_receipts_excluded_and_revision_invalidates_on_reader_or_reaction_change() {
    let mut st = ChatState::default();
    st.client_state.user_id = "@me:ex".into();
    st.selected_room_id = Some("!wa:ex".into());

    let bridge_ev: MatrixEvent = serde_json::from_value(json!({
        "rowid": 1,
        "room_id": "!wa:ex",
        "event_id": "$bridge",
        "sender": "@whatsappbot:ex",
        "type": "m.bridge",
        "state_key": "ex/whatsapp",
        "timestamp": 100i64,
        "content": {
            "bridgebot": "@custom_bridge_bot:ex",
            "protocol": { "id": "whatsapp" }
        }
    }))
    .unwrap();
    let msg1: MatrixEvent = serde_json::from_value(json!({
        "rowid": 10,
        "timeline_rowid": 1,
        "room_id": "!wa:ex",
        "event_id": "$m1",
        "sender": "@me:ex",
        "type": "m.room.message",
        "timestamp": 1000i64,
        "content": { "msgtype": "m.text", "body": "first" }
    }))
    .unwrap();
    let msg2: MatrixEvent = serde_json::from_value(json!({
        "rowid": 11,
        "timeline_rowid": 2,
        "room_id": "!wa:ex",
        "event_id": "$m2",
        "sender": "@me:ex",
        "type": "m.room.message",
        "timestamp": 1005i64,
        "content": { "msgtype": "m.text", "body": "second" },
        "reactions": { "👍": 1 }
    }))
    .unwrap();

    let mut receipts = HashMap::new();
    receipts.insert(
        "$m1".into(),
        vec![
            Receipt {
                user_id: "@whatsappbot:ex".into(),
                receipt_type: "m.read".into(),
                event_id: "$m1".into(),
                timestamp: 1001,
                ..Default::default()
            },
            Receipt {
                user_id: "@custom_bridge_bot:ex".into(),
                receipt_type: "m.read".into(),
                event_id: "$m1".into(),
                timestamp: 1002,
                ..Default::default()
            },
            Receipt {
                user_id: "@alice:ex".into(),
                receipt_type: "m.read".into(),
                event_id: "$m1".into(),
                timestamp: 1003,
                ..Default::default()
            },
        ],
    );

    let mut rooms = HashMap::new();
    rooms.insert(
        "!wa:ex".into(),
        SyncRoom {
            meta: Some(RoomMeta {
                room_id: "!wa:ex".into(),
                name: Some("Group".into()),
                ..Default::default()
            }),
            events: vec![bridge_ev, msg1, msg2],
            timeline: vec![
                TimelineTuple { timeline_rowid: 1, event_rowid: 10 },
                TimelineTuple { timeline_rowid: 2, event_rowid: 11 },
            ],
            receipts,
            ..Default::default()
        },
    );
    st.apply_sync_complete(SyncComplete { rooms, ..Default::default() });

    let r = st.rooms.get("!wa:ex").unwrap();
    let p1 = r.projected.iter().find(|m| m.event_id == "$m1").unwrap();
    assert_eq!(p1.read_by.len(), 1, "bridge bots must not appear in human read_by");
    assert_eq!(p1.read_by[0].user_id, "@alice:ex");
    let rev_m1_alice = p1.revision;
    let rev_m2_one_like = r.projected.iter().find(|m| m.event_id == "$m2").unwrap().revision;

    // Now Alice advances to $m2 while Bob reads $m1 (so $m1 STILL has read_by.len() == 1!),
    // and $m2's thumbs-up count grows from 1 -> 2 (so reactions.len() STILL == 1!).
    let mut delta_receipts = HashMap::new();
    delta_receipts.insert(
        "$m2".into(),
        vec![Receipt {
            user_id: "@alice:ex".into(),
            receipt_type: "m.read".into(),
            event_id: "$m2".into(),
            timestamp: 1010,
            ..Default::default()
        }],
    );
    delta_receipts.insert(
        "$m1".into(),
        vec![Receipt {
            user_id: "@bob:ex".into(),
            receipt_type: "m.read".into(),
            event_id: "$m1".into(),
            timestamp: 1009,
            ..Default::default()
        }],
    );
    let msg2_updated: MatrixEvent = serde_json::from_value(json!({
        "rowid": 11,
        "timeline_rowid": 2,
        "room_id": "!wa:ex",
        "event_id": "$m2",
        "sender": "@me:ex",
        "type": "m.room.message",
        "timestamp": 1005i64,
        "content": { "msgtype": "m.text", "body": "second" },
        "reactions": { "👍": 2 }
    }))
    .unwrap();
    let mut delta_rooms = HashMap::new();
    delta_rooms.insert(
        "!wa:ex".into(),
        SyncRoom {
            events: vec![msg2_updated],
            receipts: delta_receipts,
            ..Default::default()
        },
    );
    st.apply_sync_complete(SyncComplete { rooms: delta_rooms, ..Default::default() });

    let r = st.rooms.get("!wa:ex").unwrap();
    let p1_after = r.projected.iter().find(|m| m.event_id == "$m1").unwrap();
    let p2_after = r.projected.iter().find(|m| m.event_id == "$m2").unwrap();
    assert_eq!(p1_after.read_by.len(), 1);
    assert_eq!(p1_after.read_by[0].user_id, "@bob:ex");
    assert_ne!(
        p1_after.revision, rev_m1_alice,
        "swapping reader identity with same read_by.len() must invalidate row revision"
    );
    assert_eq!(p2_after.read_by.len(), 1);
    assert_eq!(p2_after.read_by[0].user_id, "@alice:ex");
    assert_ne!(
        p2_after.revision, rev_m2_one_like,
        "changing reaction count with same reactions.len() must invalidate row revision"
    );
}

#[test]
fn projection_dirty_skips_redundant_rebuilds_and_tracks_non_state_indices() {
    let mut st = ChatState::default();
    st.client_state.user_id = "@me:ex".into();
    st.selected_room_id = Some("!active:ex".into());

    let ev_state: MatrixEvent = serde_json::from_value(json!({
        "rowid": 10,
        "room_id": "!bg:ex",
        "event_id": "$s1",
        "sender": "@alice:ex",
        "type": "m.room.name",
        "timestamp": 1000i64,
        "content": { "name": "Background" }
    }))
    .unwrap();
    let ev_msg: MatrixEvent = serde_json::from_value(json!({
        "rowid": 11,
        "room_id": "!bg:ex",
        "event_id": "$m1",
        "sender": "@alice:ex",
        "type": "m.room.message",
        "timestamp": 2000i64,
        "content": { "msgtype": "m.text", "body": "hello" }
    }))
    .unwrap();

    let mut rooms = HashMap::new();
    rooms.insert(
        "!bg:ex".into(),
        SyncRoom {
            meta: Some(RoomMeta {
                room_id: "!bg:ex".into(),
                name: Some("Background".into()),
                sorting_timestamp: 2000,
                ..Default::default()
            }),
            events: vec![ev_state, ev_msg],
            timeline: vec![
                TimelineTuple { timeline_rowid: 1, event_rowid: 10 },
                TimelineTuple { timeline_rowid: 2, event_rowid: 11 },
            ],
            ..Default::default()
        },
    );
    st.apply_sync_complete(SyncComplete {
        rooms,
        ..Default::default()
    });

    // Background room stays lazy (dirty) until explicitly projected
    assert!(st.rooms["!bg:ex"].projection_dirty);
    assert!(st.rooms["!bg:ex"].projected.is_empty());

    st.ensure_room_projected("!bg:ex");
    assert!(!st.rooms["!bg:ex"].projection_dirty);
    let rev_after_first = st.rooms["!bg:ex"].timeline_revision;
    assert_eq!(st.rooms["!bg:ex"].projected.len(), 2);
    assert_eq!(st.rooms["!bg:ex"].non_state_indices, vec![1]);

    // Second call while clean must be a complete no-op
    st.ensure_room_projected("!bg:ex");
    assert_eq!(st.rooms["!bg:ex"].timeline_revision, rev_after_first);
}

#[test]
fn apply_typing_short_circuits_unchanged_users() {
    let mut st = ChatState::default();
    st.client_state.user_id = "@me:ex".into();
    st.rooms.insert(
        "!r:ex".into(),
        RoomState::new(RoomMeta {
            room_id: "!r:ex".into(),
            ..Default::default()
        }),
    );
    let rev0 = st.state_revision;

    // Own typing alone produces an empty list matching initial empty list -> no-op
    assert!(!st.apply_typing(gomuks_client::TypingData {
        room_id: "!r:ex".into(),
        user_ids: vec!["@me:ex".into()],
    }));
    assert_eq!(st.state_revision, rev0);

    // Remote user starts typing -> mutates and bumps revision
    assert!(st.apply_typing(gomuks_client::TypingData {
        room_id: "!r:ex".into(),
        user_ids: vec!["@alice:ex".into()],
    }));
    let rev1 = st.state_revision;
    assert!(rev1 > rev0);

    // Duplicate typing event with identical list -> no-op
    assert!(!st.apply_typing(gomuks_client::TypingData {
        room_id: "!r:ex".into(),
        user_ids: vec!["@alice:ex".into()],
    }));
    assert_eq!(st.state_revision, rev1);
}

#[test]
fn forwarded_vcf_call_notices_and_reply_suffix_project_cleanly() {
    let mut st = ChatState::default();
    st.client_state.user_id = "@me:ex".into();
    let mut rooms = HashMap::new();
    rooms.insert(
        "!wa_dm:ex".into(),
        SyncRoom {
            meta: Some(RoomMeta {
                room_id: "!wa_dm:ex".into(),
                name: Some("Maya Lin (WA)".into()),
                dm_user_id: Some("@whatsapp_15550199:ex".into()),
                preview_event_rowid: 2,
                sorting_timestamp: 1735000003000,
                ..Default::default()
            }),
            timeline: vec![
                TimelineTuple { timeline_rowid: 1, event_rowid: 1 },
                TimelineTuple { timeline_rowid: 2, event_rowid: 2 },
                TimelineTuple { timeline_rowid: 3, event_rowid: 3 },
            ],
            events: vec![
                serde_json::from_value(json!({
                    "rowid": 10,
                    "room_id": "!wa_dm:ex",
                    "event_id": "$mem1",
                    "sender": "@whatsapp_15550199:ex",
                    "type": "m.room.member",
                    "state_key": "@whatsapp_15550199:ex",
                    "timestamp": 1735000000000i64,
                    "content": { "membership": "join", "displayname": "Maya Lin (WA)" }
                }))
                .unwrap(),
                serde_json::from_value(json!({
                    "rowid": 1,
                    "timeline_rowid": 1,
                    "room_id": "!wa_dm:ex",
                    "event_id": "$vcf1",
                    "sender": "@whatsapp_15550199:ex",
                    "type": "m.room.message",
                    "timestamp": 1735000001000i64,
                    "content": {
                        "msgtype": "m.file",
                        "body": "↷ Forwarded message",
                        "filename": "ContactCard.vcf",
                        "format": "org.matrix.custom.html",
                        "formatted_body": "<em>↷ Forwarded message</em>",
                        "url": "mxc://ex/vcf1",
                        "org.matrix.msc4553.forwarded": true
                    }
                }))
                .unwrap(),
                serde_json::from_value(json!({
                    "rowid": 2,
                    "timeline_rowid": 2,
                    "room_id": "!wa_dm:ex",
                    "event_id": "$call1",
                    "sender": "@whatsapp_15550199:ex",
                    "type": "m.room.message",
                    "timestamp": 1735000002000i64,
                    "content": {
                        "msgtype": "m.notice",
                        "body": "Incoming call. Use the WhatsApp app to answer."
                    }
                }))
                .unwrap(),
                serde_json::from_value(json!({
                    "rowid": 3,
                    "timeline_rowid": 3,
                    "room_id": "!wa_dm:ex",
                    "event_id": "$rep1",
                    "sender": "@me:ex",
                    "type": "m.room.message",
                    "timestamp": 1735000003000i64,
                    "content": {
                        "msgtype": "m.text",
                        "body": "Got it!",
                        "m.relates_to": {
                            "m.in_reply_to": { "event_id": "$vcf1" }
                        }
                    }
                }))
                .unwrap(),
            ],
            ..Default::default()
        },
    );
    st.apply_sync_complete(SyncComplete {
        clear_state: true,
        rooms,
        ..Default::default()
    });

    let room = &st.rooms["!wa_dm:ex"];
    assert_eq!(room.projected.len(), 3);

    // Forwarded .vcf sets is_forwarded without rendering duplicate "↷ Forwarded message" caption
    assert_eq!(room.projected[0].kind, MessageKind::File);
    assert!(room.projected[0].is_forwarded);
    assert_eq!(room.projected[0].media_caption, None);
    assert_eq!(room.projected[0].media_caption_markdown, None);

    // Verbose WhatsApp bridge call string projects as a calm CallNotice & clean preview
    assert_eq!(room.projected[1].kind, MessageKind::CallNotice);
    assert_eq!(room.projected[1].body, "Incoming call");
    assert_eq!(room.preview_line(), "Incoming call");

    // Reply quote strips "(WA)" bridge suffix from sender name
    let reply = room.projected[2].reply_to.as_ref().expect("reply quote");
    assert_eq!(reply.sender_name, "Maya Lin");
}

#[test]
fn html_only_forwarded_caption_suppressed_and_revision_invalidates_on_decrypt_and_reply_fetch() {
    let mut st = ChatState::default();
    st.client_state.user_id = "@me:ex".into();
    let mut rooms = HashMap::new();
    rooms.insert(
        "!r:ex".into(),
        SyncRoom {
            meta: Some(RoomMeta {
                room_id: "!r:ex".into(),
                name: Some("Audit Room".into()),
                ..Default::default()
            }),
            timeline: vec![
                TimelineTuple { timeline_rowid: 1, event_rowid: 1 },
                TimelineTuple { timeline_rowid: 2, event_rowid: 2 },
                TimelineTuple { timeline_rowid: 3, event_rowid: 3 },
            ],
            events: vec![
                // Forwarded status signaled ONLY via HTML data-mx-forwarded-notice (no JSON flag!)
                serde_json::from_value(json!({
                    "rowid": 1,
                    "timeline_rowid": 1,
                    "room_id": "!r:ex",
                    "event_id": "$html_fwd",
                    "sender": "@alice:ex",
                    "type": "m.room.message",
                    "timestamp": 1735000001000i64,
                    "content": {
                        "msgtype": "m.file",
                        "body": "↷ Forwarded message",
                        "filename": "Card.vcf",
                        "format": "org.matrix.custom.html",
                        "formatted_body": "<p data-mx-forwarded-notice><em>↷ Forwarded message</em></p>",
                        "url": "mxc://ex/card1"
                    }
                }))
                .unwrap(),
                // Initially undecrypted message
                serde_json::from_value(json!({
                    "rowid": 2,
                    "timeline_rowid": 2,
                    "room_id": "!r:ex",
                    "event_id": "$enc1",
                    "sender": "@alice:ex",
                    "type": "m.room.encrypted",
                    "timestamp": 1735000002000i64,
                    "content": { "algorithm": "m.megolm.v1.aes-sha2" },
                    "decrypted_type": "",
                    "decrypted": { "error": "Unable to decrypt: missing key" }
                }))
                .unwrap(),
                // Reply pointing at an unloaded target event
                serde_json::from_value(json!({
                    "rowid": 3,
                    "timeline_rowid": 3,
                    "room_id": "!r:ex",
                    "event_id": "$rep_missing",
                    "sender": "@bob:ex",
                    "type": "m.room.message",
                    "timestamp": 1735000003000i64,
                    "content": {
                        "msgtype": "m.text",
                        "body": "Replying to old event",
                        "m.relates_to": {
                            "m.in_reply_to": { "event_id": "$older_target" }
                        }
                    }
                }))
                .unwrap(),
            ],
            ..Default::default()
        },
    );
    st.apply_sync_complete(SyncComplete {
        clear_state: true,
        rooms,
        ..Default::default()
    });
    st.ensure_room_projected("!r:ex");

    let proj0 = &st.rooms["!r:ex"].projected;
    assert!(proj0[0].is_forwarded);
    assert_eq!(proj0[0].media_caption, None);
    assert_eq!(proj0[0].media_caption_markdown, None);

    let enc_rev_before = proj0[1].revision;
    let rep_rev_before = proj0[2].revision;

    // Decryption arrives in-place -> revision MUST change so memoized row repaints!
    let decrypted_ev: MatrixEvent = serde_json::from_value(json!({
        "rowid": 2,
        "timeline_rowid": 2,
        "room_id": "!r:ex",
        "event_id": "$enc1",
        "sender": "@alice:ex",
        "type": "m.room.encrypted",
        "decrypted_type": "m.room.message",
        "timestamp": 1735000002000i64,
        "content": {},
        "decrypted": { "msgtype": "m.text", "body": "Decrypted hello!" }
    }))
    .unwrap();
    st.apply_events_decrypted(gomuks_client::EventsDecrypted {
        room_id: "!r:ex".into(),
        events: vec![decrypted_ev],
        preview_event_rowid: 2,
        ..Default::default()
    });

    // Missing reply target arrives via FetchEvent -> reply row revision MUST change!
    let fetched_target: MatrixEvent = serde_json::from_value(json!({
        "rowid": 99,
        "room_id": "!r:ex",
        "event_id": "$older_target",
        "sender": "@alice:ex",
        "type": "m.room.message",
        "timestamp": 1735000000100i64,
        "content": { "msgtype": "m.text", "body": "Original older message" }
    }))
    .unwrap();
    st.apply_single_fetched_event(fetched_target);
    st.ensure_room_projected("!r:ex");

    let proj1 = &st.rooms["!r:ex"].projected;
    assert_eq!(proj1[1].kind, MessageKind::Text);
    assert_eq!(proj1[1].body, "Decrypted hello!");
    assert_ne!(proj1[1].revision, enc_rev_before);

    assert_eq!(
        proj1[2].reply_to.as_ref().unwrap().preview,
        "Original older message"
    );
    assert_ne!(proj1[2].revision, rep_rev_before);
}

#[test]
fn read_receipts_hide_sender_resolve_skipped_relations_and_keep_watermark() {
    let mut st = ChatState::default();
    st.client_state.user_id = "@me:ex".into();

    let mut receipts = HashMap::new();
    // Alice sent $m2 and Matrix advanced her read cursor to $m2 (must NOT render under $m2!).
    // Charlie read up to skipped reaction $rx1 (must resolve onto preceding displayed $m2!).
    receipts.insert(
        "$m2".into(),
        vec![Receipt {
            user_id: "@alice:ex".into(),
            receipt_type: "m.read".into(),
            thread_id: String::new(),
            event_id: "$m2".into(),
            timestamp: 0,
        }],
    );
    receipts.insert(
        "$rx1".into(),
        vec![Receipt {
            user_id: "@charlie:ex".into(),
            receipt_type: "m.read".into(),
            thread_id: String::new(),
            event_id: "$rx1".into(),
            timestamp: 0,
        }],
    );

    let mut rooms = HashMap::new();
    rooms.insert(
        "!r:ex".into(),
        SyncRoom {
            meta: Some(RoomMeta {
                room_id: "!r:ex".into(),
                name: Some("Chat".into()),
                ..Default::default()
            }),
            timeline: vec![
                TimelineTuple { timeline_rowid: 1, event_rowid: 1 },
                TimelineTuple { timeline_rowid: 2, event_rowid: 2 },
                TimelineTuple { timeline_rowid: 3, event_rowid: 3 },
            ],
            events: vec![
                serde_json::from_value(json!({
                    "rowid": 1,
                    "timeline_rowid": 1,
                    "room_id": "!r:ex",
                    "event_id": "$m1",
                    "sender": "@me:ex",
                    "type": "m.room.message",
                    "timestamp": 1735000001000i64,
                    "content": { "msgtype": "m.text", "body": "Hi!" }
                }))
                .unwrap(),
                serde_json::from_value(json!({
                    "rowid": 2,
                    "timeline_rowid": 2,
                    "room_id": "!r:ex",
                    "event_id": "$m2",
                    "sender": "@alice:ex",
                    "type": "m.room.message",
                    "timestamp": 1735000002000i64,
                    "content": { "msgtype": "m.text", "body": "Hello back" }
                }))
                .unwrap(),
                serde_json::from_value(json!({
                    "rowid": 3,
                    "timeline_rowid": 3,
                    "room_id": "!r:ex",
                    "event_id": "$rx1",
                    "sender": "@me:ex",
                    "type": "m.reaction",
                    "timestamp": 1735000003000i64,
                    "content": {
                        "m.relates_to": { "rel_type": "m.annotation", "event_id": "$m2", "key": "👍" }
                    }
                }))
                .unwrap(),
            ],
            receipts,
            ..Default::default()
        },
    );
    st.apply_sync_complete(SyncComplete {
        clear_state: true,
        rooms,
        ..Default::default()
    });
    st.ensure_room_projected("!r:ex");

    // Historical timestamp=0 receipt on older $m1 must NOT move @charlie:ex backwards!
    st.rooms.get_mut("!r:ex").unwrap().upsert_receipts(
        "$m1".into(),
        vec![Receipt {
            user_id: "@charlie:ex".into(),
            receipt_type: "m.read".into(),
            thread_id: String::new(),
            event_id: "$m1".into(),
            timestamp: 0,
        }],
    );
    st.ensure_room_projected("!r:ex");

    let room = &st.rooms["!r:ex"];
    assert_eq!(room.projected.len(), 2);
    // $m1 (mine): Charlie didn't move backwards, Alice's cursor is on $m2,
    // and both Alice & Charlie have read past $m1 so `seen_by_others` lists both!
    assert!(room.projected[0].read_by.is_empty());
    assert_eq!(room.projected[0].seen_by_others.len(), 2);
    // $m2 (Alice's): Alice's own receipt is hidden, Charlie's reaction receipt resolves onto $m2;
    // `seen_by_others` stays empty on other people's messages.
    assert_eq!(room.projected[1].read_by.len(), 1);
    assert_eq!(room.projected[1].read_by[0].user_id, "@charlie:ex");
    assert!(room.projected[1].seen_by_others.is_empty());
    // Watermark for PiP ✓✓ covers $m1 (index 0) because other humans have read through index 1.
    assert_eq!(room.max_other_read_projected_index("@me:ex"), Some(1));
}

#[test]
fn sync_notifications_suppress_clear_state_coalesce_catchup_and_clear_on_remote_read() {
    let mut st = ChatState::default();
    st.client_state.user_id = "@me:ex".into();
    st.initialized = true;
    st.window_focused = false;

    let make_msg = |rowid: i64, eid: &str, body: &str| -> MatrixEvent {
        serde_json::from_value(json!({
            "rowid": rowid,
            "timeline_rowid": rowid,
            "room_id": "!r:ex",
            "event_id": eid,
            "sender": "@alice:ex",
            "type": "m.room.message",
            "timestamp": 1735000000000i64 + rowid * 1000,
            "content": { "msgtype": "m.text", "body": body }
        }))
        .unwrap()
    };

    // 1. clear_state=true must NEVER fire desktop notifications even if initialized=true
    let mut rooms_clear = HashMap::new();
    rooms_clear.insert(
        "!r:ex".into(),
        SyncRoom {
            meta: Some(RoomMeta {
                room_id: "!r:ex".into(),
                name: Some("Alice".into()),
                unread_notifications: 1,
                ..Default::default()
            }),
            timeline: vec![TimelineTuple { timeline_rowid: 1, event_rowid: 1 }],
            events: vec![make_msg(1, "$m1", "Old")],
            notifications: vec![SyncNotification {
                event_rowid: 1,
                sound: true,
                highlight: false,
            }],
            ..Default::default()
        },
    );
    let clear_alerts = st.apply_sync_complete(SyncComplete {
        clear_state: true,
        rooms: rooms_clear,
        ..Default::default()
    });
    assert!(clear_alerts.is_empty());

    // 2. catchup=true with 2 queued notifications coalesces to at most the latest 1 per room
    let mut rooms_catchup = HashMap::new();
    rooms_catchup.insert(
        "!r:ex".into(),
        SyncRoom {
            meta: Some(RoomMeta {
                room_id: "!r:ex".into(),
                name: Some("Alice".into()),
                unread_notifications: 2,
                preview_event_rowid: 3,
                ..Default::default()
            }),
            timeline: vec![
                TimelineTuple { timeline_rowid: 2, event_rowid: 2 },
                TimelineTuple { timeline_rowid: 3, event_rowid: 3 },
            ],
            events: vec![make_msg(2, "$m2", "First"), make_msg(3, "$m3", "Latest")],
            notifications: vec![
                SyncNotification { event_rowid: 2, sound: true, highlight: false },
                SyncNotification { event_rowid: 3, sound: true, highlight: false },
            ],
            ..Default::default()
        },
    );
    let catchup_alerts = st.apply_sync_complete(SyncComplete {
        catchup: true,
        rooms: rooms_catchup,
        ..Default::default()
    });
    assert_eq!(catchup_alerts.len(), 1);
    assert_eq!(catchup_alerts[0].event_id, "$m3");

    // 3. Combined sync with new message + own m.read on that latest event clears unread count
    let mut receipts_own = HashMap::new();
    receipts_own.insert(
        "$m4".into(),
        vec![Receipt {
            user_id: "@me:ex".into(),
            receipt_type: "m.read".into(),
            thread_id: String::new(),
            event_id: "$m4".into(),
            timestamp: 1735000010000,
        }],
    );
    let mut rooms_read = HashMap::new();
    rooms_read.insert(
        "!r:ex".into(),
        SyncRoom {
            meta: Some(RoomMeta {
                room_id: "!r:ex".into(),
                name: Some("Alice".into()),
                unread_notifications: 1,
                unread_messages: 1,
                preview_event_rowid: 4,
                ..Default::default()
            }),
            timeline: vec![TimelineTuple { timeline_rowid: 4, event_rowid: 4 }],
            events: vec![make_msg(4, "$m4", "Read on phone")],
            receipts: receipts_own,
            ..Default::default()
        },
    );
    st.apply_sync_complete(SyncComplete {
        rooms: rooms_read,
        ..Default::default()
    });
    assert!(!st.rooms["!r:ex"].has_numeric_unread());
}

#[test]
fn media_album_and_file_bundle_grouping_hoists_captions_and_respects_barriers() {
    let mut st = ChatState::default();
    st.client_state.user_id = "@me:ex".into();
    st.selected_room_id = Some("!r:ex".into());

    let make_img = |rowid: i64, eid: &str, sender: &str, ts: i64, mxc: &str, fname: &str, cap: Option<&str>| -> MatrixEvent {
        let mut content = json!({
            "msgtype": "m.image",
            "url": mxc,
            "filename": fname,
            "body": cap.unwrap_or(fname),
            "info": { "mimetype": "image/jpeg", "w": 1200, "h": 900, "size": 240_000 }
        });
        if cap.is_none() {
            content.as_object_mut().unwrap().remove("filename");
        }
        serde_json::from_value(json!({
            "rowid": rowid,
            "timeline_rowid": rowid,
            "room_id": "!r:ex",
            "event_id": eid,
            "sender": sender,
            "type": "m.room.message",
            "timestamp": ts,
            "content": content
        }))
        .unwrap()
    };

    let make_file = |rowid: i64, eid: &str, sender: &str, ts: i64, mxc: &str, fname: &str, cap: Option<&str>| -> MatrixEvent {
        let mut content = json!({
            "msgtype": "m.file",
            "url": mxc,
            "filename": fname,
            "body": cap.unwrap_or(fname),
            "info": { "mimetype": "application/pdf", "size": 520_000 }
        });
        if cap.is_none() {
            content.as_object_mut().unwrap().remove("filename");
        }
        serde_json::from_value(json!({
            "rowid": rowid,
            "timeline_rowid": rowid,
            "room_id": "!r:ex",
            "event_id": eid,
            "sender": sender,
            "type": "m.room.message",
            "timestamp": ts,
            "content": content
        }))
        .unwrap()
    };

    let base_ts = 1_735_000_000_000i64;
    let events = vec![
        // 1. WhatsApp-style receive: 3 consecutive photos with caption on item #0
        make_img(1, "$wa1", "@alice:ex", base_ts, "mxc://ex/p1", "p1.jpg", Some("Trip photos")),
        make_img(2, "$wa2", "@alice:ex", base_ts + 1_000, "mxc://ex/p2", "p2.jpg", None),
        make_img(3, "$wa3", "@alice:ex", base_ts + 2_000, "mxc://ex/p3", "p3.jpg", None),
        // 2. RuneChat-style send: 2 consecutive PDFs with caption on tail item, followed by an uncaptioned PDF
        make_file(4, "$f1", "@me:ex", base_ts + 10_000, "mxc://ex/f1", "report-a.pdf", None),
        make_file(5, "$f2", "@me:ex", base_ts + 11_000, "mxc://ex/f2", "report-b.pdf", Some("Please review both")),
        // Subsequent uncaptioned PDF must NOT slide under the closed tail-captioned bundle!
        make_file(6, "$f3", "@me:ex", base_ts + 12_000, "mxc://ex/f3", "extra.pdf", None),
    ];
    let timeline: Vec<TimelineTuple> = events
        .iter()
        .map(|e| TimelineTuple {
            timeline_rowid: e.rowid,
            event_rowid: e.rowid,
        })
        .collect();

    let mut receipts = HashMap::new();
    receipts.insert(
        "$f2".into(),
        vec![Receipt {
            user_id: "@alice:ex".into(),
            receipt_type: "m.read".into(),
            thread_id: String::new(),
            event_id: "$f2".into(),
            timestamp: base_ts + 15_000,
        }],
    );

    let mut rooms = HashMap::new();
    rooms.insert(
        "!r:ex".into(),
        SyncRoom {
            meta: Some(RoomMeta {
                room_id: "!r:ex".into(),
                name: Some("Alice".into()),
                ..Default::default()
            }),
            timeline,
            events,
            receipts,
            ..Default::default()
        },
    );
    st.apply_sync_complete(SyncComplete { rooms, ..Default::default() });

    let r = &st.rooms["!r:ex"];
    assert_eq!(r.projected.len(), 3, "expected MediaAlbum(3) + FileBundle(2) + single File");

    // 1. MediaAlbum anchored on $wa1 with hoisted caption
    let alb = &r.projected[0];
    assert_eq!(alb.kind, MessageKind::MediaAlbum);
    assert_eq!(alb.event_id, "$wa1");
    assert_eq!(alb.bundle_items.len(), 3);
    assert_eq!(alb.media_caption.as_deref(), Some("Trip photos"));
    assert!(alb.contains_event_id("$wa3"));
    assert_eq!(r.projected_row_key_for_event("$wa3"), Some("$wa1"));

    // 2. FileBundle anchored on $f1 with tail caption hoisted and secondary receipt resolved
    let fb = &r.projected[1];
    assert_eq!(fb.kind, MessageKind::FileBundle);
    assert_eq!(fb.event_id, "$f1");
    assert_eq!(fb.bundle_items.len(), 2);
    assert_eq!(fb.media_caption.as_deref(), Some("Please review both"));
    assert_eq!(r.projected_row_key_for_event("$f2"), Some("$f1"));
    assert_eq!(r.max_other_read_projected_index("@me:ex"), Some(1));

    // 3. Trailing uncaptioned PDF stays separate (did not slide under tail caption)
    let f3 = &r.projected[2];
    assert_eq!(f3.kind, MessageKind::File);
    assert_eq!(f3.event_id, "$f3");
    assert!(f3.bundle_items.is_empty());

    // 4. Room Info -> Media expands bundles back into all 3 photos + 3 files
    let gallery = r.media_gallery_items();
    assert_eq!(gallery.len(), 6);
    assert_eq!(
        gallery.iter().filter(|g| g.kind == MessageKind::Image).count(),
        3
    );
    assert_eq!(
        gallery.iter().filter(|g| g.kind == MessageKind::File).count(),
        3
    );
}

#[test]
fn multi_video_local_echoes_never_leapfrog_or_bump_prefix_when_global_timeline_rowid_jumps() {
    let mut st = ChatState::default();
    st.client_state.user_id = "@me:ex".into();
    st.selected_room_id = Some("!r:ex".into());

    let mut rooms = HashMap::new();
    rooms.insert(
        "!r:ex".into(),
        SyncRoom {
            meta: Some(RoomMeta {
                room_id: "!r:ex".into(),
                name: Some("Alice".into()),
                ..Default::default()
            }),
            timeline: vec![TimelineTuple {
                timeline_rowid: 1000,
                event_rowid: 100,
            }],
            events: vec![serde_json::from_value(json!({
                "rowid": 100,
                "room_id": "!r:ex",
                "event_id": "$prev",
                "sender": "@alice:ex",
                "type": "m.room.message",
                "timestamp": 1_735_000_000_000i64,
                "content": { "msgtype": "m.text", "body": "send the clips" }
            }))
            .unwrap()],
            ..Default::default()
        },
    );
    st.apply_sync_complete(SyncComplete { rooms, ..Default::default() });

    let mk_video_echo = |rowid: i64, txn: &str, name: &str, ts: i64| -> MatrixEvent {
        serde_json::from_value(json!({
            "rowid": rowid,
            "room_id": "!r:ex",
            "event_id": format!("~hicli-{txn}"),
            "transaction_id": txn,
            "sender": "@me:ex",
            "type": "m.room.message",
            "timestamp": ts,
            "send_error": "not sent",
            "content": {
                "msgtype": "m.video",
                "body": name,
                "url": format!("mxc://ex/{txn}"),
                "info": { "mimetype": "video/mp4", "size": 500_000, "w": 1280, "h": 720 }
            }
        }))
        .unwrap()
    };

    st.apply_local_echo_batch(vec![
        mk_video_echo(501, "txn-v1", "clip1.mp4", 1_735_000_010_000),
        mk_video_echo(502, "txn-v2", "clip2.mp4", 1_735_000_010_050),
        mk_video_echo(503, "txn-v3", "clip3.mp4", 1_735_000_010_100),
    ]);

    let r = &st.rooms["!r:ex"];
    assert_eq!(r.projected.len(), 4);
    assert_eq!(r.oldest_timeline_rowid(), 1000);
    let initial_prefix_rev = r.prefix_revision;
    let expected_keys: Vec<String> = r.projected.iter().map(|m| m.row_key.clone()).collect();
    assert_eq!(expected_keys, vec!["$prev", "txn:txn-v1", "txn:txn-v2", "txn:txn-v3"]);

    // Confirm clip1, clip2, clip3 one-by-one with global SQLite timeline_rowids far above 1000.
    for (idx, (rowid, txn, real_id, real_tid, name, ts)) in [
        (501i64, "txn-v1", "$real-v1", 1050i64, "clip1.mp4", 1_735_000_010_000i64),
        (502i64, "txn-v2", "$real-v2", 1055i64, "clip2.mp4", 1_735_000_010_050i64),
        (503i64, "txn-v3", "$real-v3", 1060i64, "clip3.mp4", 1_735_000_010_100i64),
    ]
    .into_iter()
    .enumerate()
    {
        let confirmed: MatrixEvent = serde_json::from_value(json!({
            "rowid": rowid,
            "room_id": "!r:ex",
            "event_id": real_id,
            "transaction_id": txn,
            "sender": "@me:ex",
            "type": "m.room.message",
            "timestamp": ts,
            "content": {
                "msgtype": "m.video",
                "body": name,
                "url": format!("mxc://ex/{txn}"),
                "info": { "mimetype": "video/mp4", "size": 500_000, "w": 1280, "h": 720 }
            }
        }))
        .unwrap();

        st.apply_send_complete(SendComplete {
            event: confirmed.clone(),
            error: None,
        });
        let r = &st.rooms["!r:ex"];
        assert_eq!(
            r.projected.iter().map(|m| m.row_key.as_str()).collect::<Vec<_>>(),
            vec!["$prev", "txn:txn-v1", "txn:txn-v2", "txn:txn-v3"],
            "order must never change on SendComplete step {idx}"
        );
        assert_eq!(r.prefix_revision, initial_prefix_rev, "prefix must not reset on SendComplete");

        // Now SyncComplete arrives with real server timeline_rowid (1050 / 1055 / 1060)
        // AND with transaction_id stripped (testing event_id fallback stability!).
        let mut sync_ev = confirmed;
        sync_ev.transaction_id = None;
        let mut sync_rooms = HashMap::new();
        sync_rooms.insert(
            "!r:ex".into(),
            SyncRoom {
                timeline: vec![TimelineTuple {
                    timeline_rowid: real_tid,
                    event_rowid: rowid,
                }],
                events: vec![sync_ev],
                ..Default::default()
            },
        );
        st.apply_sync_complete(SyncComplete {
            rooms: sync_rooms,
            ..Default::default()
        });
        let r = &st.rooms["!r:ex"];
        assert_eq!(
            r.projected.iter().map(|m| m.row_key.as_str()).collect::<Vec<_>>(),
            vec!["$prev", "txn:txn-v1", "txn:txn-v2", "txn:txn-v3"],
            "videos must NEVER leapfrog on SyncComplete step {idx}"
        );
        assert_eq!(
            r.projected[idx + 1].event_id,
            real_id,
            "confirmed event_id must be reflected"
        );
        assert_eq!(
            r.prefix_revision, initial_prefix_rev,
            "prefix_revision must NOT bump when order and row_keys are unchanged"
        );
    }
}

#[test]
fn multi_photo_album_batch_keeps_grouping_and_order_through_partial_confirmations_and_stale_echo_race() {
    let mut st = ChatState::default();
    st.client_state.user_id = "@me:ex".into();
    st.selected_room_id = Some("!r:ex".into());

    let mut rooms = HashMap::new();
    rooms.insert(
        "!r:ex".into(),
        SyncRoom {
            meta: Some(RoomMeta {
                room_id: "!r:ex".into(),
                name: Some("Bob".into()),
                ..Default::default()
            }),
            timeline: vec![TimelineTuple {
                timeline_rowid: 200,
                event_rowid: 10,
            }],
            events: vec![serde_json::from_value(json!({
                "rowid": 10,
                "room_id": "!r:ex",
                "event_id": "$old",
                "sender": "@bob:ex",
                "type": "m.room.message",
                "timestamp": 1_735_000_000_000i64,
                "content": { "msgtype": "m.text", "body": "hi" }
            }))
            .unwrap()],
            ..Default::default()
        },
    );
    st.apply_sync_complete(SyncComplete { rooms, ..Default::default() });

    let mk_img = |rowid: i64, eid: &str, txn: &str, body: &str, fname: &str, pending: bool, ts: i64| -> MatrixEvent {
        let mut val = json!({
            "rowid": rowid,
            "room_id": "!r:ex",
            "event_id": eid,
            "transaction_id": txn,
            "sender": "@me:ex",
            "type": "m.room.message",
            "timestamp": ts,
            "content": {
                "msgtype": "m.image",
                "body": body,
                "filename": fname,
                "url": format!("mxc://ex/{txn}"),
                "info": { "mimetype": "image/jpeg", "w": 800, "h": 600 }
            }
        });
        if pending {
            val["send_error"] = json!("not sent");
        }
        serde_json::from_value(val).unwrap()
    };

    // Simulate Race: SendComplete for photo #1 arrives BEFORE apply_local_echo_batch!
    st.apply_send_complete(SendComplete {
        event: mk_img(601, "$p1", "tx1", "p1.jpg", "p1.jpg", false, 1_735_000_020_000),
        error: None,
    });

    // Now apply_local_echo_batch arrives with stale echo for #1 plus pending echoes for #2 and #3 (caption on #3).
    st.apply_local_echo_batch(vec![
        mk_img(601, "~hicli-1", "tx1", "p1.jpg", "p1.jpg", true, 1_735_000_020_000),
        mk_img(602, "~hicli-2", "tx2", "p2.jpg", "p2.jpg", true, 1_735_000_020_020),
        mk_img(603, "~hicli-3", "tx3", "Weekend pics", "p3.jpg", true, 1_735_000_020_040),
    ]);

    let r = &st.rooms["!r:ex"];
    assert_eq!(r.projected.len(), 2, "must render as [$old, MediaAlbum(3)] on frame 1");
    let alb = &r.projected[1];
    assert_eq!(alb.kind, MessageKind::MediaAlbum);
    assert_eq!(alb.event_id, "$p1", "stale local echo must NEVER downgrade confirmed $p1");
    assert_eq!(alb.row_key, "txn:tx1");
    assert_eq!(alb.bundle_items.len(), 3);
    assert!(!alb.bundle_items[0].is_pending);
    assert!(alb.bundle_items[1].is_pending);
    assert!(alb.bundle_items[2].is_pending);
    assert_eq!(alb.media_caption.as_deref(), Some("Weekend pics"));
    let prefix_rev = r.prefix_revision;

    // Now SyncComplete confirms #1 with jumped timeline_rowid = 900 while #2 and #3 are still pending!
    let mut sync_rooms = HashMap::new();
    sync_rooms.insert(
        "!r:ex".into(),
        SyncRoom {
            timeline: vec![TimelineTuple {
                timeline_rowid: 900,
                event_rowid: 601,
            }],
            events: vec![mk_img(601, "$p1", "tx1", "p1.jpg", "p1.jpg", false, 1_735_000_020_000)],
            ..Default::default()
        },
    );
    st.apply_sync_complete(SyncComplete {
        rooms: sync_rooms,
        ..Default::default()
    });

    let r = &st.rooms["!r:ex"];
    assert_eq!(r.projected.len(), 2, "album must NOT split when #1 confirms before #2/#3");
    let alb = &r.projected[1];
    assert_eq!(alb.kind, MessageKind::MediaAlbum);
    assert_eq!(alb.row_key, "txn:tx1");
    assert_eq!(
        alb.bundle_items.iter().map(|b| b.event_id.as_str()).collect::<Vec<_>>(),
        vec!["$p1", "~hicli-2", "~hicli-3"]
    );
    assert_eq!(alb.media_caption.as_deref(), Some("Weekend pics"));
    assert_eq!(r.prefix_revision, prefix_rev);
}
