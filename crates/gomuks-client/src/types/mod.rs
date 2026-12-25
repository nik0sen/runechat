// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

mod event;
mod rpc;
mod sync;

pub use event::*;
pub use rpc::*;
pub use sync::*;

use serde::{Deserialize, Deserializer, Serialize};

fn de_null_default<'de, D, T>(d: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Default + Deserialize<'de>,
{
    Ok(Option::<T>::deserialize(d)?.unwrap_or_default())
}

// ---------------------------------------------------------------------------
// Wire framing
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
pub struct WsOutgoing<T: Serialize> {
    pub command: String,
    pub request_id: i64,
    pub data: T,
}

#[derive(Debug, Deserialize)]
pub struct WsIncoming {
    pub command: String,
    #[serde(default)]
    pub request_id: i64,
    #[serde(default)]
    pub data: Option<Box<serde_json::value::RawValue>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConnectionStatus {
    Connecting,
    Connected,
    Reconnecting(String),
}

/// High-level events pushed from `GomuksClient` to `chat-state`.
#[derive(Debug, Clone)]
pub enum ServerEvent {
    Connection(ConnectionStatus),
    RunId(RunIdData),
    ClientState(ClientState),
    SyncStatus(SyncStatusData),
    ImageAuthToken(String),
    InitComplete,
    SyncComplete(Box<SyncComplete>),
    EventsDecrypted(EventsDecrypted),
    Typing(TypingData),
    SendComplete(Box<SendComplete>),
}
