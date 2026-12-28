// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

pub mod client;
pub mod config;
pub mod error;
pub mod types;

pub use client::GomuksClient;
pub use config::GomuksConfig;
pub use error::{GomuksError, Result};
pub use types::*;

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn encrypted_event_promotes_decrypted_fields() {
        let ev: MatrixEvent = serde_json::from_value(json!({
            "rowid": 42,
            "room_id": "!r:ex",
            "event_id": "$e1",
            "sender": "@a:ex",
            "type": "m.room.encrypted",
            "timestamp": 1735000000000i64,
            "content": { "algorithm": "m.megolm.v1.aes-sha2" },
            "decrypted_type": "m.room.message",
            "decrypted": {
                "msgtype": "m.text",
                "body": "hello world",
                "m.relates_to": { "m.in_reply_to": { "event_id": "$e0" } }
            },
            "reactions": { "👍": 2, "👎": 0 },
            "own_reactions": { "👍": ["$r1"] }
        }))
        .unwrap();

        assert_eq!(ev.effective_type(), "m.room.message");
        assert_eq!(ev.body(), "hello world");
        assert_eq!(ev.reply_to_event_id(), Some("$e0"));
        assert!(!ev.is_redacted());
        assert!(!ev.is_pending_send());
        assert_eq!(ev.real_send_error(), None);
    }

    #[test]
    fn send_complete_tolerates_object_error_and_reads_event_send_error() {
        let sc: SendComplete = serde_json::from_value(json!({
            "event": {
                "rowid": 5,
                "room_id": "!r:ex",
                "event_id": "~hicli-1",
                "send_error": "M_FORBIDDEN: cannot send"
            },
            "error": {}
        }))
        .unwrap();
        assert_eq!(sc.event.real_send_error(), Some("M_FORBIDDEN: cannot send"));

        let pending: MatrixEvent = serde_json::from_value(json!({
            "rowid": 6,
            "send_error": "not sent"
        }))
        .unwrap();
        assert!(pending.is_pending_send());
        assert_eq!(pending.real_send_error(), None);
    }

    #[test]
    fn parse_mxc_extracts_server_and_id() {
        assert_eq!(
            GomuksClient::parse_mxc("mxc://matrix.example.org/abc123").unwrap(),
            ("matrix.example.org", "abc123")
        );
        assert!(GomuksClient::parse_mxc("https://example.com/a").is_err());
    }

    #[test]
    fn encrypted_media_extracts_mxc_dimensions_and_size() {
        let ev: MatrixEvent = serde_json::from_value(json!({
            "type": "m.room.message",
            "content": {
                "msgtype": "m.image",
                "body": "pic.png",
                "file": { "url": "mxc://ex/123" },
                "info": { "w": 800, "h": 600, "size": 4096, "mimetype": "image/png" }
            }
        }))
        .unwrap();
        assert_eq!(ev.media_mxc(), Some(("mxc://ex/123", true)));
        assert_eq!(ev.media_dimensions(), Some((800, 600)));
        assert_eq!(ev.media_size(), Some(4096));
    }

    #[test]
    fn go_null_map_values_and_slices_deserialize_cleanly() {
        let sync: SyncComplete = serde_json::from_value(json!({
            "space_edges": { "!sp:ex": null },
            "invited_rooms": [{ "room_id": "!inv:ex", "invite_state": null }],
            "rooms": {
                "!r:ex": {
                    "receipts": { "$e1": null },
                    "events": [{
                        "rowid": 1,
                        "event_id": "$e1",
                        "own_reactions": { "👍": null }
                    }]
                }
            }
        }))
        .unwrap();
        assert_eq!(sync.space_edges["!sp:ex"].len(), 0);
        assert_eq!(sync.invited_rooms[0].invite_state.len(), 0);
        assert_eq!(sync.rooms["!r:ex"].receipts["$e1"].len(), 0);
        assert_eq!(sync.rooms["!r:ex"].events[0].own_reactions["👍"].len(), 0);
    }
}
