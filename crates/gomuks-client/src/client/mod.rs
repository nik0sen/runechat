// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

mod media;
mod rpc;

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
use serde_json::Value;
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
}
