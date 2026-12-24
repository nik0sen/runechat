// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

use thiserror::Error;

#[derive(Debug, Error)]
pub enum GomuksError {
    #[error("HTTP error: {0}")]
    Http(#[from] reqwest::Error),
    #[error("WebSocket error: {0}")]
    WebSocket(String),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Authentication failed: {0}")]
    Auth(String),
    #[error("RPC error ({command}): {message}")]
    Rpc { command: String, message: String },
    #[error("Not connected to gomuks daemon")]
    NotConnected,
    #[error("RPC request timed out: {0}")]
    Timeout(String),
    #[error("Invalid MXC URI: {0}")]
    InvalidMxc(String),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

pub type Result<T> = std::result::Result<T, GomuksError>;
