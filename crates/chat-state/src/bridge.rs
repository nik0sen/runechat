// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

use gomuks_client::MatrixEvent;
use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum BridgeKind {
    WhatsApp,
    Telegram,
    Signal,
    Discord,
    Slack,
    Instagram,
    Messenger,
    Other(String),
}

impl BridgeKind {
    pub fn short_badge(&self) -> &str {
        match self {
            Self::WhatsApp => "WA",
            Self::Telegram => "TG",
            Self::Signal => "SIG",
            Self::Discord => "DC",
            Self::Slack => "SLK",
            Self::Instagram => "IG",
            Self::Messenger => "MSG",
            Self::Other(s) => s.as_str(),
        }
    }

    pub fn label(&self) -> &str {
        match self {
            Self::WhatsApp => "WhatsApp",
            Self::Telegram => "Telegram",
            Self::Signal => "Signal",
            Self::Discord => "Discord",
            Self::Slack => "Slack",
            Self::Instagram => "Instagram",
            Self::Messenger => "Messenger",
            Self::Other(s) => s.as_str(),
        }
    }

    pub fn from_protocol_id(id: &str) -> Self {
        let low = id.trim().to_ascii_lowercase();
        if low.contains("whatsapp") {
            Self::WhatsApp
        } else if low.contains("telegram") {
            Self::Telegram
        } else if low.contains("signal") {
            Self::Signal
        } else if low.contains("discord") {
            Self::Discord
        } else if low.contains("slack") {
            Self::Slack
        } else if low.contains("instagram") {
            Self::Instagram
        } else if low.contains("meta") || low.contains("messenger") || low.contains("facebook") {
            Self::Messenger
        } else if low.is_empty() {
            Self::Other("BR".to_owned())
        } else {
            Self::Other(low.chars().take(4).collect::<String>().to_ascii_uppercase())
        }
    }

    /// Detects bridge from an `m.bridge` or `uk.half-shot.bridge` state event.
    pub fn from_state_event(ev: &MatrixEvent) -> Option<Self> {
        let et = ev.effective_type();
        if et != "m.bridge" && et != "uk.half-shot.bridge" && et != "com.beeper.bridge" {
            return None;
        }
        let c = ev.effective_content();
        let proto = c
            .get("protocol")
            .and_then(|p| p.get("id").or_else(|| p.get("displayname")))
            .and_then(Value::as_str)
            .or_else(|| c.get("network").and_then(|n| n.get("displayname")).and_then(Value::as_str));
        proto.map(Self::from_protocol_id)
    }

    /// Extracts the `bridgebot` MXID from an `m.bridge` / `uk.half-shot.bridge` state event.
    pub fn bridge_bot_from_state_event(ev: &MatrixEvent) -> Option<String> {
        let et = ev.effective_type();
        if et != "m.bridge" && et != "uk.half-shot.bridge" && et != "com.beeper.bridge" {
            return None;
        }
        ev.effective_content()
            .get("bridgebot")
            .and_then(Value::as_str)
            .filter(|s| s.starts_with('@'))
            .map(str::to_owned)
    }

    /// True if `mxid` is the room's bridge bot (which sends delivery `m.read` receipts when
    /// forwarding outgoing messages to the bridged network, not human read receipts).
    pub fn is_bridge_bot_mxid(mxid: &str, room_bridge_bot: Option<&str>) -> bool {
        if room_bridge_bot == Some(mxid) {
            return true;
        }
        let Some(local) = mxid.strip_prefix('@').and_then(|s| s.split(':').next()) else {
            return false;
        };
        matches!(
            local.to_ascii_lowercase().as_str(),
            "whatsappbot"
                | "telegrambot"
                | "signalbot"
                | "discordbot"
                | "slackbot"
                | "imessagebot"
                | "instagrambot"
                | "metabot"
                | "gmessagesbot"
                | "messengerbot"
        )
    }

    /// Heuristic fallback from a DM partner's MXID (`@whatsapp_...`, `@telegram_...`, etc.).
    pub fn from_mxid_heuristic(mxid: &str) -> Option<Self> {
        let local = mxid.strip_prefix('@')?.split(':').next()?.to_ascii_lowercase();
        if local.starts_with("whatsapp_") || local.starts_with("wa_") {
            Some(Self::WhatsApp)
        } else if local.starts_with("telegram_") || local.starts_with("tg_") {
            Some(Self::Telegram)
        } else if local.starts_with("signal_") {
            Some(Self::Signal)
        } else if local.starts_with("discord_") {
            Some(Self::Discord)
        } else if local.starts_with("slack_") {
            Some(Self::Slack)
        } else if local.starts_with("instagram_") || local.starts_with("ig_") {
            Some(Self::Instagram)
        } else if local.starts_with("meta_") || local.starts_with("facebook_") {
            Some(Self::Messenger)
        } else {
            None
        }
    }
}
