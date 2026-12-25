// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

use serde_json::{Value, json};

use super::GomuksClient;
use crate::error::Result;
use crate::types::*;

impl GomuksClient {

    pub async fn get_state(&self) -> Result<ClientState> {
        self.call("get_state", json!({})).await
    }

    pub async fn login(&self, homeserver_url: String, username: String, password: String) -> Result<()> {
        self.call_unit("login", LoginParams { homeserver_url, username, password }).await
    }

    pub async fn verify(&self, recovery_key: String) -> Result<()> {
        self.call_unit("verify", VerifyParams { recovery_key }).await
    }

    pub async fn logout(&self) -> Result<()> {
        self.call_unit("logout", LogoutParams {}).await
    }

    pub async fn get_room_state(
        &self,
        room_id: &str,
        fetch_members: bool,
        include_members: bool,
    ) -> Result<Vec<MatrixEvent>> {
        self.call(
            "get_room_state",
            GetRoomStateParams {
                room_id: room_id.to_owned(),
                refetch: false,
                fetch_members,
                include_members,
            },
        )
        .await
    }

    pub async fn get_specific_room_state(&self, keys: Vec<RoomStateKey>) -> Result<Vec<MatrixEvent>> {
        self.call("get_specific_room_state", GetSpecificRoomStateParams { keys })
            .await
    }

    pub async fn paginate(
        &self,
        room_id: &str,
        max_timeline_id: i64,
        limit: i32,
    ) -> Result<PaginateResponse> {
        self.call(
            "paginate",
            PaginateParams {
                room_id: room_id.to_owned(),
                max_timeline_id,
                limit,
                reset: false,
            },
        )
        .await
    }

    pub async fn paginate_thread(
        &self,
        room_id: &str,
        thread_root: &str,
        since: &str,
        limit: i32,
    ) -> Result<ManualPaginationResponse> {
        self.call(
            "paginate_manual",
            PaginateManualParams {
                room_id: room_id.to_owned(),
                thread_root: Some(thread_root.to_owned()),
                since: since.to_owned(),
                direction: "b".to_owned(),
                limit,
            },
        )
        .await
    }

    pub async fn get_event(&self, room_id: &str, event_id: &str) -> Result<MatrixEvent> {
        self.call(
            "get_event",
            GetEventParams {
                room_id: room_id.to_owned(),
                event_id: event_id.to_owned(),
                unredact: false,
            },
        )
        .await
    }

    pub async fn get_related_events(
        &self,
        room_id: &str,
        event_id: &str,
        relation_type: &str,
    ) -> Result<Vec<MatrixEvent>> {
        self.call(
            "get_related_events",
            GetRelatedEventsParams {
                room_id: room_id.to_owned(),
                event_id: event_id.to_owned(),
                relation_type: relation_type.to_owned(),
                event_type: String::new(),
            },
        )
        .await
    }

    pub async fn send_message(&self, params: SendMessageParams) -> Result<MatrixEvent> {
        self.call("send_message", params).await
    }

    pub async fn send_reaction(
        &self,
        room_id: &str,
        target_event_id: &str,
        emoji: &str,
    ) -> Result<MatrixEvent> {
        self.call(
            "send_event",
            SendEventParams {
                room_id: room_id.to_owned(),
                event_type: "m.reaction".to_owned(),
                content: json!({
                    "m.relates_to": {
                        "rel_type": "m.annotation",
                        "event_id": target_event_id,
                        "key": emoji,
                    }
                }),
                disable_encryption: false,
                synchronous: false,
            },
        )
        .await
    }

    pub async fn redact_event(
        &self,
        room_id: &str,
        event_id: &str,
        reason: &str,
    ) -> Result<RedactEventResponse> {
        self.call(
            "redact_event",
            RedactEventParams {
                room_id: room_id.to_owned(),
                event_id: event_id.to_owned(),
                reason: reason.to_owned(),
            },
        )
        .await
    }

    pub async fn resend_event(&self, transaction_id: &str) -> Result<MatrixEvent> {
        self.call(
            "resend_event",
            ResendEventParams {
                transaction_id: transaction_id.to_owned(),
            },
        )
        .await
    }

    pub async fn rerequest_session(
        &self,
        room_id: &str,
        session_id: &str,
        sender: &str,
    ) -> Result<()> {
        self.call_unit(
            "rerequest_session",
            RerequestSessionParams {
                room_id: room_id.to_owned(),
                session_id: session_id.to_owned(),
                sender: sender.to_owned(),
            },
        )
        .await
    }

    pub async fn set_typing(&self, room_id: &str, timeout_ms: i64) -> Result<()> {
        self.call_unit(
            "set_typing",
            SetTypingParams {
                room_id: room_id.to_owned(),
                timeout: timeout_ms,
            },
        )
        .await
    }

    pub async fn ensure_group_session_shared(&self, room_id: &str) -> Result<()> {
        self.call_unit(
            "ensure_group_session_shared",
            EnsureGroupSessionParams {
                room_id: room_id.to_owned(),
            },
        )
        .await
    }

    pub async fn mark_read(&self, room_id: &str, event_id: &str, thread_id: &str) -> Result<()> {
        self.mark_read_with_type(room_id, event_id, "m.read", thread_id)
            .await
    }

    pub async fn mark_read_with_type(
        &self,
        room_id: &str,
        event_id: &str,
        receipt_type: &str,
        thread_id: &str,
    ) -> Result<()> {
        self.call_unit(
            "mark_read",
            MarkReadParams {
                room_id: room_id.to_owned(),
                event_id: event_id.to_owned(),
                receipt_type: receipt_type.to_owned(),
                thread_id: thread_id.to_owned(),
            },
        )
        .await
    }

    pub async fn search_local(
        &self,
        query: &str,
        room_id: Option<&str>,
        limit: i32,
        next_batch: &str,
    ) -> Result<ManualPaginationResponse> {
        self.call(
            "search_local",
            SearchLocalParams {
                search_term: query.to_owned(),
                raw_like: String::new(),
                limit,
                room_ids: room_id.map(|r| vec![r.to_owned()]).unwrap_or_default(),
                senders: Vec::new(),
                sort_by_time: true,
                next_batch: next_batch.to_owned(),
            },
        )
        .await
    }

    pub async fn join_room(&self, room_id_or_alias: &str, from_invite: bool) -> Result<JoinRoomResponse> {
        self.call(
            "join_room",
            JoinRoomParams {
                room_id_or_alias: room_id_or_alias.to_owned(),
                via: Vec::new(),
                reason: String::new(),
                from_invite,
            },
        )
        .await
    }

    pub async fn leave_room(&self, room_id: &str) -> Result<()> {
        self.call_unit(
            "leave_room",
            LeaveRoomParams {
                room_id: room_id.to_owned(),
                reason: String::new(),
            },
        )
        .await
    }

    pub async fn mute_room(&self, room_id: &str, muted: bool) -> Result<bool> {
        self.call(
            "mute_room",
            MuteRoomParams {
                room_id: room_id.to_owned(),
                muted,
            },
        )
        .await
    }

    pub async fn send_event(
        &self,
        room_id: &str,
        event_type: &str,
        content: Value,
    ) -> Result<MatrixEvent> {
        self.call(
            "send_event",
            SendEventParams {
                room_id: room_id.to_owned(),
                event_type: event_type.to_owned(),
                content,
                disable_encryption: false,
                synchronous: false,
            },
        )
        .await
    }

    pub async fn set_state(
        &self,
        room_id: &str,
        event_type: &str,
        state_key: &str,
        content: Value,
    ) -> Result<String> {
        self.call(
            "set_state",
            SendStateEventParams {
                room_id: room_id.to_owned(),
                event_type: event_type.to_owned(),
                state_key: state_key.to_owned(),
                content,
            },
        )
        .await
    }

    pub async fn set_membership(
        &self,
        action: &str,
        room_id: &str,
        user_id: &str,
        reason: &str,
    ) -> Result<()> {
        self.call_unit(
            "set_membership",
            SetMembershipParams {
                action: action.to_owned(),
                room_id: room_id.to_owned(),
                user_id: user_id.to_owned(),
                reason: reason.to_owned(),
            },
        )
        .await
    }

    pub async fn set_account_data(
        &self,
        room_id: Option<&str>,
        event_type: &str,
        content: Value,
    ) -> Result<()> {
        self.call_unit(
            "set_account_data",
            SetAccountDataParams {
                room_id: room_id.map(str::to_owned),
                event_type: event_type.to_owned(),
                content,
            },
        )
        .await
    }

    pub async fn create_room(&self, params: CreateRoomParams) -> Result<CreateRoomResponse> {
        self.call("create_room", params).await
    }

    pub async fn get_room_summary(&self, room_id_or_alias: &str) -> Result<RoomSummaryResponse> {
        self.call(
            "get_room_summary",
            GetRoomSummaryParams {
                room_id_or_alias: room_id_or_alias.to_owned(),
                via: Vec::new(),
            },
        )
        .await
    }

    pub async fn get_profile(&self, user_id: &str) -> Result<GetProfileResponse> {
        self.call(
            "get_profile",
            GetProfileParams {
                user_id: user_id.to_owned(),
            },
        )
        .await
    }

    pub async fn set_profile_field(&self, field: &str, value: Value) -> Result<()> {
        self.call_unit(
            "set_profile_field",
            SetProfileFieldParams {
                field: field.to_owned(),
                value,
            },
        )
        .await
    }

    pub async fn get_profile_encryption_info(&self, user_id: &str) -> Result<ProfileEncryptionInfo> {
        self.call(
            "get_profile_encryption_info",
            GetProfileParams {
                user_id: user_id.to_owned(),
            },
        )
        .await
    }

    pub async fn track_user_devices(&self, user_id: &str) -> Result<ProfileEncryptionInfo> {
        self.call(
            "track_user_devices",
            GetProfileParams {
                user_id: user_id.to_owned(),
            },
        )
        .await
    }

    pub async fn get_own_devices(&self) -> Result<GetOwnDevicesResponse> {
        self.call("get_own_devices", json!({})).await
    }

    pub async fn get_mentions(
        &self,
        max_timestamp: i64,
        unread_type: i32,
        limit: i32,
        room_id: Option<&str>,
    ) -> Result<GetMentionsResponse> {
        self.call(
            "get_mentions",
            GetMentionsParams {
                max_timestamp,
                unread_type,
                limit,
                room_id: room_id.map(str::to_owned),
            },
        )
        .await
    }

    pub async fn search_server(
        &self,
        query: &str,
        room_id: Option<&str>,
        limit: i32,
        next_batch: &str,
    ) -> Result<ManualPaginationResponse> {
        self.call(
            "search_server",
            SearchServerParams {
                search_term: query.to_owned(),
                limit,
                room_ids: room_id.map(|r| vec![r.to_owned()]).unwrap_or_default(),
                sort_by_time: true,
                next_batch: next_batch.to_owned(),
            },
        )
        .await
    }

    pub async fn get_event_context(
        &self,
        room_id: &str,
        event_id: &str,
        limit: i32,
    ) -> Result<EventContextResponse> {
        self.call(
            "get_event_context",
            GetEventContextParams {
                room_id: room_id.to_owned(),
                event_id: event_id.to_owned(),
                limit,
            },
        )
        .await
    }

    pub async fn pause_sync(&self) -> Result<()> {
        self.call_unit("pause_sync", json!({})).await
    }

    pub async fn resume_sync(&self) -> Result<()> {
        self.call_unit("resume_sync", json!({})).await
    }

    pub async fn reset_network_connections(&self) -> Result<()> {
        self.call_unit("reset_network_connections", json!({})).await
    }

}
