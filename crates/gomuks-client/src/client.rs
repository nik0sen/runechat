// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
use std::time::Duration;

use base64::Engine as _;
use futures_util::{SinkExt, StreamExt};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::value::RawValue;
use serde_json::{Value, json};
use tokio::sync::{Mutex, RwLock, mpsc, oneshot};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::protocol::WebSocketConfig;
use tokio_tungstenite::tungstenite::{self, Message};
use tracing::{debug, info, warn};

use crate::config::GomuksConfig;
use crate::error::{GomuksError, Result};
use crate::types::*;

struct PendingRpc {
    command: String,
    tx: oneshot::Sender<Result<Option<Box<RawValue>>>>,
}

struct ResumeState {
    run_id: String,
    listener_id: u64,
    last_received_event: i64,
    last_server_ts: i64,
}

/// Thread-safe, cloneable handle to a running `gomuks` daemon connection.
#[derive(Clone)]
pub struct GomuksClient {
    config: Arc<GomuksConfig>,
    http: reqwest::Client,
    auth_token: Arc<RwLock<Option<String>>>,
    image_auth_token: Arc<RwLock<Option<String>>>,
    next_req_id: Arc<AtomicI64>,
    ws_tx: Arc<RwLock<Option<mpsc::UnboundedSender<String>>>>,
    pending: Arc<Mutex<HashMap<i64, PendingRpc>>>,
    media_cache_dir: PathBuf,
    last_neg_event: Arc<AtomicI64>,
    last_listener_id: Arc<AtomicU64>,
}

impl GomuksClient {
    pub fn new(config: GomuksConfig) -> Self {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(60))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        let media_cache_dir = GomuksConfig::media_cache_dir();
        let _ = std::fs::create_dir_all(&media_cache_dir);
        Self {
            config: Arc::new(config),
            http,
            auth_token: Arc::new(RwLock::new(None)),
            image_auth_token: Arc::new(RwLock::new(None)),
            next_req_id: Arc::new(AtomicI64::new(1)),
            ws_tx: Arc::new(RwLock::new(None)),
            pending: Arc::new(Mutex::new(HashMap::new())),
            media_cache_dir,
            last_neg_event: Arc::new(AtomicI64::new(0)),
            last_listener_id: Arc::new(AtomicU64::new(0)),
        }
    }

    pub fn config(&self) -> &GomuksConfig {
        &self.config
    }

    fn basic_auth_header(&self) -> String {
        let raw = format!("{}:{}", self.config.username, self.config.password);
        let b64 = base64::engine::general_purpose::STANDARD.encode(raw);
        format!("Basic {b64}")
    }

    /// Exchanges Basic Auth for a 7-day HMAC `gomuks_auth` cookie token (avoids 150ms bcrypt per request).
    pub async fn authenticate(&self) -> Result<Option<String>> {
        let url = format!(
            "{}/_gomuks/auth?output=json&no_prompt=true&insecure_cookie=true",
            self.config.base_url.trim_end_matches('/')
        );
        let mut req = self.http.post(&url);
        if !self.config.username.is_empty() && !self.config.password.is_empty() {
            req = req.header("Authorization", self.basic_auth_header());
        }
        let resp = req.send().await?;
        let status = resp.status();
        if status == reqwest::StatusCode::NO_CONTENT {
            *self.auth_token.write().await = None;
            return Ok(None);
        }
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(GomuksError::Auth(format!("HTTP {status}: {body}")));
        }
        let val: Value = resp.json().await?;
        let token = val
            .get("token")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .ok_or_else(|| GomuksError::Auth("missing token in /_gomuks/auth response".into()))?;
        *self.auth_token.write().await = Some(token.clone());
        Ok(Some(token))
    }

    async fn cookie_or_auth_header(&self) -> Result<Option<(&'static str, String)>> {
        if let Some(tok) = self.auth_token.read().await.clone() {
            return Ok(Some(("Cookie", format!("gomuks_auth={tok}"))));
        }
        if let Some(tok) = self.authenticate().await? {
            return Ok(Some(("Cookie", format!("gomuks_auth={tok}"))));
        }
        Ok(None)
    }

    /// Spawns the resilient WebSocket background loop and returns a receiver for server push events.
    pub fn spawn_event_loop(&self) -> mpsc::UnboundedReceiver<ServerEvent> {
        let (ev_tx, ev_rx) = mpsc::unbounded_channel();
        let client = self.clone();
        tokio::spawn(async move {
            client.run_ws_loop(ev_tx).await;
        });
        ev_rx
    }

    async fn run_ws_loop(&self, ev_tx: mpsc::UnboundedSender<ServerEvent>) {
        let mut resume = ResumeState {
            run_id: String::new(),
            listener_id: 0,
            last_received_event: 0,
            last_server_ts: 0,
        };
        let mut backoff = Duration::from_millis(500);

        loop {
            let _ = ev_tx.send(ServerEvent::Connection(ConnectionStatus::Connecting));
            match self.connect_once(&mut resume, &ev_tx).await {
                Ok(()) => {
                    backoff = Duration::from_millis(500);
                }
                Err(err) => {
                    warn!("gomuks websocket disconnected: {err}");
                    if matches!(err, GomuksError::Auth(_)) {
                        *self.auth_token.write().await = None;
                    }
                    let _ = ev_tx.send(ServerEvent::Connection(ConnectionStatus::Reconnecting(
                        err.to_string(),
                    )));
                    tokio::time::sleep(backoff).await;
                    backoff = (backoff * 2).min(Duration::from_secs(10));
                }
            }
            // Fail any in-flight RPCs on disconnect
            *self.ws_tx.write().await = None;
            let mut pending = self.pending.lock().await;
            for (_, p) in pending.drain() {
                let _ = p.tx.send(Err(GomuksError::NotConnected));
            }
        }
    }

    async fn connect_once(
        &self,
        resume: &mut ResumeState,
        ev_tx: &mpsc::UnboundedSender<ServerEvent>,
    ) -> Result<()> {
        let auth = self.cookie_or_auth_header().await?;
        let mut url = format!("{}/_gomuks/websocket", self.config.ws_base_url());
        let mut qs: Vec<String> = Vec::new();
        if !resume.run_id.is_empty() {
            qs.push(format!("run_id={}", urlencoding::encode(&resume.run_id)));
        }
        if resume.last_received_event < 0 {
            qs.push(format!("last_received_event={}", resume.last_received_event));
        }
        if resume.listener_id > 0 {
            qs.push(format!("prev_listener_id={}", resume.listener_id));
        }
        if resume.last_server_ts > 0 {
            qs.push(format!("last_server_ts={}", resume.last_server_ts));
        }
        if !qs.is_empty() {
            url.push('?');
            url.push_str(&qs.join("&"));
        }

        let mut req = url
            .into_client_request()
            .map_err(|e| GomuksError::WebSocket(e.to_string()))?;
        if let Some((k, v)) = auth {
            req.headers_mut().insert(
                tungstenite::http::header::HeaderName::from_static(if k == "Cookie" {
                    "cookie"
                } else {
                    "authorization"
                }),
                tungstenite::http::HeaderValue::from_str(&v)
                    .map_err(|e| GomuksError::WebSocket(e.to_string()))?,
            );
        }

        let mut ws_cfg = WebSocketConfig::default();
        ws_cfg.max_message_size = Some(64 * 1024 * 1024);
        ws_cfg.max_frame_size = Some(64 * 1024 * 1024);

        let (ws_stream, _) =
            tokio_tungstenite::connect_async_with_config(req, Some(ws_cfg), false)
                .await
                .map_err(|e| {
                    let s = e.to_string();
                    if s.contains("401") {
                        GomuksError::Auth(s)
                    } else {
                        GomuksError::WebSocket(s)
                    }
                })?;

        info!("connected to gomuks websocket");
        let _ = ev_tx.send(ServerEvent::Connection(ConnectionStatus::Connected));

        let (mut sink, mut stream) = ws_stream.split();
        let (out_tx, mut out_rx) = mpsc::unbounded_channel::<String>();
        *self.ws_tx.write().await = Some(out_tx.clone());

        let writer = tokio::spawn(async move {
            while let Some(text) = out_rx.recv().await {
                if sink.send(Message::Text(text.into())).await.is_err() {
                    break;
                }
            }
        });

        let mut ping_interval = tokio::time::interval(Duration::from_secs(15));
        ping_interval.tick().await; // skip immediate tick

        let result: Result<()> = loop {
            tokio::select! {
                _ = ping_interval.tick() => {
                    let req_id = self.next_req_id.fetch_add(1, Ordering::Relaxed);
                    let last_id = self.last_neg_event.load(Ordering::Relaxed);
                    let frame = WsOutgoing {
                        command: "ping".to_owned(),
                        request_id: req_id,
                        data: PingParams { last_received_id: last_id },
                    };
                    if let Ok(json_str) = serde_json::to_string(&frame)
                        && out_tx.send(json_str).is_err()
                    {
                        break Err(GomuksError::WebSocket("writer channel closed".into()));
                    }
                }
                msg = stream.next() => {
                    let Some(msg) = msg else {
                        break Err(GomuksError::WebSocket("stream ended".into()));
                    };
                    match msg {
                        Ok(Message::Text(text)) => {
                            if let Err(e) = self.handle_incoming_text(&text, resume, ev_tx).await {
                                warn!(
                                    "failed to parse incoming gomuks frame ({} bytes): {e}",
                                    text.len()
                                );
                            }
                        }
                        Ok(Message::Close(frame)) => {
                            let reason = frame.map(|f| format!("{} {}", f.code, f.reason)).unwrap_or_default();
                            break Err(GomuksError::WebSocket(format!("closed: {reason}")));
                        }
                        Ok(Message::Ping(_) | Message::Pong(_) | Message::Binary(_) | Message::Frame(_)) => {}
                        Err(e) => {
                            break Err(GomuksError::WebSocket(e.to_string()));
                        }
                    }
                }
            }
        };

        writer.abort();
        result
    }

    async fn handle_incoming_text(
        &self,
        text: &str,
        resume: &mut ResumeState,
        ev_tx: &mpsc::UnboundedSender<ServerEvent>,
    ) -> Result<()> {
        let frame: WsIncoming = serde_json::from_str(text)?;
        if frame.request_id < 0 {
            resume.last_received_event = frame.request_id;
            self.last_neg_event.store(frame.request_id, Ordering::Relaxed);
        }

        let raw_str = frame.data.as_deref().map(RawValue::get).unwrap_or("null");

        match frame.command.as_str() {
            "pong" => {}
            "response" => {
                if let Some(p) = self.pending.lock().await.remove(&frame.request_id) {
                    let _ = p.tx.send(Ok(frame.data));
                }
            }
            "error" => {
                let msg = serde_json::from_str::<String>(raw_str)
                    .unwrap_or_else(|_| raw_str.to_owned());
                if let Some(p) = self.pending.lock().await.remove(&frame.request_id) {
                    let _ = p.tx.send(Err(GomuksError::Rpc {
                        command: p.command,
                        message: msg,
                    }));
                } else {
                    warn!("unmatched gomuks error (req={}): {msg}", frame.request_id);
                }
            }
            "run_id" => {
                let data: RunIdData = serde_json::from_str(raw_str)?;
                resume.run_id = data.run_id.clone();
                resume.listener_id = data.listener_id;
                self.last_listener_id.store(data.listener_id, Ordering::Relaxed);
                let _ = ev_tx.send(ServerEvent::RunId(data));
            }
            "client_state" => {
                let data: ClientState = serde_json::from_str(raw_str)?;
                let _ = ev_tx.send(ServerEvent::ClientState(data));
            }
            "sync_status" => {
                let data: SyncStatusData = serde_json::from_str(raw_str)?;
                let _ = ev_tx.send(ServerEvent::SyncStatus(data));
            }
            "image_auth_token" => {
                if let Ok(tok) = serde_json::from_str::<String>(raw_str) {
                    *self.image_auth_token.write().await = Some(tok.clone());
                    let _ = ev_tx.send(ServerEvent::ImageAuthToken(tok));
                }
            }
            "init_complete" => {
                let _ = ev_tx.send(ServerEvent::InitComplete);
            }
            "sync_complete" => {
                let data: SyncComplete = serde_json::from_str(raw_str)?;
                if data.server_timestamp > 0 {
                    resume.last_server_ts = data.server_timestamp;
                }
                let _ = ev_tx.send(ServerEvent::SyncComplete(Box::new(data)));
            }
            "events_decrypted" => {
                let data: EventsDecrypted = serde_json::from_str(raw_str)?;
                let _ = ev_tx.send(ServerEvent::EventsDecrypted(data));
            }
            "typing" => {
                let data: TypingData = serde_json::from_str(raw_str)?;
                let _ = ev_tx.send(ServerEvent::Typing(data));
            }
            "send_complete" => {
                let data: SendComplete = serde_json::from_str(raw_str)?;
                let _ = ev_tx.send(ServerEvent::SendComplete(Box::new(data)));
            }
            other => {
                debug!("ignoring unknown gomuks event: {other}");
            }
        }
        Ok(())
    }

    /// Calls a gomuks WebSocket RPC command and awaits its JSON response.
    pub async fn call<Req: Serialize, Resp: DeserializeOwned>(
        &self,
        command: &str,
        data: Req,
    ) -> Result<Resp> {
        let tx_ws = self
            .ws_tx
            .read()
            .await
            .clone()
            .ok_or(GomuksError::NotConnected)?;
        let req_id = self.next_req_id.fetch_add(1, Ordering::Relaxed);
        let frame = WsOutgoing {
            command: command.to_owned(),
            request_id: req_id,
            data,
        };
        let encoded = serde_json::to_string(&frame)?;

        let (resp_tx, resp_rx) = oneshot::channel();
        self.pending.lock().await.insert(
            req_id,
            PendingRpc {
                command: command.to_owned(),
                tx: resp_tx,
            },
        );

        if tx_ws.send(encoded).is_err() {
            self.pending.lock().await.remove(&req_id);
            return Err(GomuksError::NotConnected);
        }

        let raw = match tokio::time::timeout(Duration::from_secs(45), resp_rx).await {
            Ok(Ok(res)) => res?,
            Ok(Err(_)) => {
                self.pending.lock().await.remove(&req_id);
                return Err(GomuksError::NotConnected);
            }
            Err(_) => {
                self.pending.lock().await.remove(&req_id);
                return Err(GomuksError::Timeout(command.to_owned()));
            }
        };

        let raw_str = raw.as_deref().map(RawValue::get).unwrap_or("null");
        Ok(serde_json::from_str(raw_str)?)
    }

    pub async fn call_unit<Req: Serialize>(&self, command: &str, data: Req) -> Result<()> {
        let _: Value = self.call(command, data).await?;
        Ok(())
    }

    // -----------------------------------------------------------------------
    // Typed RPC wrappers
    // -----------------------------------------------------------------------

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

    // -----------------------------------------------------------------------
    // HTTP Media Download (with E2EE decryption) & Upload
    // -----------------------------------------------------------------------

    pub fn parse_mxc(mxc: &str) -> Result<(&str, &str)> {
        let rest = mxc
            .strip_prefix("mxc://")
            .ok_or_else(|| GomuksError::InvalidMxc(mxc.to_owned()))?;
        let (server, media_id) = rest
            .split_once('/')
            .ok_or_else(|| GomuksError::InvalidMxc(mxc.to_owned()))?;
        if server.is_empty() || media_id.is_empty() {
            return Err(GomuksError::InvalidMxc(mxc.to_owned()));
        }
        Ok((server, media_id))
    }

    pub fn cache_key_path(&self, mxc: &str, encrypted: bool, avatar_thumb: bool) -> PathBuf {
        let safe: String = mxc
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
            .collect();
        let suffix = match (encrypted, avatar_thumb) {
            (_, true) => "avatar.webp",
            (true, false) => "enc.bin",
            (false, false) => "plain.bin",
        };
        self.media_cache_dir.join(format!("{safe}.{suffix}"))
    }

    /// Strips zero-payload JPEG DHT (`0xFF 0xC4 0x00 0x02`) markers emitted between scans
    /// by WhatsApp's progressive JPEG encoder off the UI thread before caching on disk.
    pub fn sanitize_jpeg_empty_dht_bytes(bytes: Vec<u8>) -> Vec<u8> {
        if bytes.len() < 6 || bytes[0] != 0xFF || bytes[1] != 0xD8 {
            return bytes;
        }
        let mut out: Option<Vec<u8>> = None;
        let mut i = 2usize;
        let len = bytes.len();

        while i < len {
            if bytes[i] != 0xFF {
                if let Some(buf) = &mut out {
                    buf.push(bytes[i]);
                }
                i += 1;
                continue;
            }
            let marker_start = i;
            while i < len && bytes[i] == 0xFF {
                i += 1;
            }
            if i >= len {
                if let Some(buf) = &mut out {
                    buf.extend_from_slice(&bytes[marker_start..]);
                }
                break;
            }
            let marker = bytes[i];
            i += 1;

            if marker == 0xD9 {
                if let Some(buf) = &mut out {
                    buf.extend_from_slice(&bytes[marker_start..]);
                }
                break;
            }
            if marker == 0x00 || marker == 0x01 || (0xD0..=0xD8).contains(&marker) {
                if let Some(buf) = &mut out {
                    buf.extend_from_slice(&bytes[marker_start..i]);
                }
                continue;
            }
            if i + 2 > len {
                if let Some(buf) = &mut out {
                    buf.extend_from_slice(&bytes[marker_start..]);
                }
                break;
            }
            let seg_len = u16::from_be_bytes([bytes[i], bytes[i + 1]]) as usize;
            if seg_len < 2 || i + seg_len > len {
                if let Some(buf) = &mut out {
                    buf.extend_from_slice(&bytes[marker_start..]);
                }
                break;
            }
            let seg_end = i + seg_len;

            if marker == 0xC4 && seg_len == 2 {
                let _ = out.get_or_insert_with(|| {
                    let mut v = Vec::with_capacity(len);
                    v.extend_from_slice(&bytes[..marker_start]);
                    v
                });
                i = seg_end;
                continue;
            }

            if let Some(buf) = &mut out {
                buf.extend_from_slice(&bytes[marker_start..seg_end]);
            }
            i = seg_end;

            if marker == 0xDA {
                let scan_start = i;
                while i < len {
                    if bytes[i] == 0xFF {
                        if i + 1 >= len {
                            i = len;
                            break;
                        }
                        let next = bytes[i + 1];
                        if next == 0x00 || (0xD0..=0xD7).contains(&next) {
                            i += 2;
                            continue;
                        }
                        if next == 0xFF {
                            i += 1;
                            continue;
                        }
                        break;
                    }
                    i += 1;
                }
                if let Some(buf) = &mut out {
                    buf.extend_from_slice(&bytes[scan_start..i]);
                }
            }
        }

        out.unwrap_or(bytes)
    }

    /// Downloads media via `gomuks` (transparently decrypts E2EE attachments) and caches on disk.
    pub async fn download_media(
        &self,
        mxc: &str,
        encrypted: bool,
        avatar_thumb: bool,
    ) -> Result<Vec<u8>> {
        self.download_media_with_keys(mxc, encrypted, avatar_thumb, None)
            .await
    }

    /// Downloads media via `gomuks`, optionally passing v2 `EncryptedFileKeys` as fallback query
    /// parameters so uncached/paginated encrypted files and thumbnails always decrypt reliably.
    pub async fn download_media_with_keys(
        &self,
        mxc: &str,
        encrypted: bool,
        avatar_thumb: bool,
        keys: Option<&EncryptedFileKeys>,
    ) -> Result<Vec<u8>> {
        let cache_path = self.cache_key_path(mxc, encrypted, avatar_thumb);
        if let Ok(bytes) = tokio::fs::read(&cache_path).await
            && !bytes.is_empty()
        {
            let orig_len = bytes.len();
            let clean = Self::sanitize_jpeg_empty_dht_bytes(bytes);
            if clean.len() != orig_len {
                let _ = tokio::fs::write(&cache_path, &clean).await;
            }
            return Ok(clean);
        }

        let (server, media_id) = Self::parse_mxc(mxc)?;
        let mut url = format!(
            "{}/_gomuks/media/{}/{}?encrypted={}",
            self.config.base_url.trim_end_matches('/'),
            urlencoding::encode(server),
            urlencoding::encode(media_id),
            if encrypted { "true" } else { "false" }
        );
        if avatar_thumb {
            url.push_str("&thumbnail=avatar");
        }
        if encrypted
            && let Some(k) = keys
        {
            url.push_str("&crypto_version=v2&crypto_key=");
            url.push_str(&urlencoding::encode(&k.key));
            url.push_str("&crypto_iv=");
            url.push_str(&urlencoding::encode(&k.iv));
            url.push_str("&crypto_hash=");
            url.push_str(&urlencoding::encode(&k.sha256));
        }

        let mut req = self.http.get(&url);
        if let Some(img_tok) = self.image_auth_token.read().await.clone() {
            req = req.header("Authorization", format!("Image {img_tok}"));
        } else if let Some((k, v)) = self.cookie_or_auth_header().await? {
            req = req.header(k, v);
        }

        let resp = req.send().await?;
        let resp = if resp.status() == reqwest::StatusCode::UNAUTHORIZED {
            *self.auth_token.write().await = None;
            let mut retry = self.http.get(&url);
            if let Some((k, v)) = self.cookie_or_auth_header().await? {
                retry = retry.header(k, v);
            }
            retry.send().await?
        } else {
            resp
        };

        if !resp.status().is_success() {
            return Err(GomuksError::Rpc {
                command: "media_download".into(),
                message: format!("HTTP {} for {mxc}", resp.status()),
            });
        }
        let bytes = Self::sanitize_jpeg_empty_dht_bytes(resp.bytes().await?.to_vec());
        if !bytes.is_empty() {
            let _ = tokio::fs::write(&cache_path, &bytes).await;
        }
        Ok(bytes)
    }

    /// Uploads raw file bytes via `POST /_gomuks/upload`, returning `base_content` for `send_message`.
    pub async fn upload_media(
        &self,
        bytes: Vec<u8>,
        filename: &str,
        content_type: &str,
        encrypt: bool,
        voice_message: bool,
    ) -> Result<Value> {
        let mut url = format!(
            "{}/_gomuks/upload?filename={}&encrypt={}",
            self.config.base_url.trim_end_matches('/'),
            urlencoding::encode(filename),
            if encrypt { "true" } else { "false" }
        );
        if voice_message {
            url.push_str("&voice_message=true");
        }

        let mut req = self
            .http
            .post(&url)
            .header("Content-Type", content_type)
            .body(bytes);
        if let Some((k, v)) = self.cookie_or_auth_header().await? {
            req = req.header(k, v);
        }
        let resp = req.send().await?;
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(GomuksError::Rpc {
                command: "upload".into(),
                message: format!("HTTP {status}: {text}"),
            });
        }
        Ok(resp.json().await?)
    }
}
