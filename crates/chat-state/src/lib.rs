// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

pub mod bridge;
pub mod html;
pub mod model;
pub mod store;

pub use bridge::BridgeKind;
pub use html::{
    is_big_emoji_text, matrix_html_to_markdown, parse_bridge_call_notice, strip_forwarded_prefix,
    strip_plain_reply_fallback,
};
pub use model::*;
pub use store::{
    ChatState, ComposerTarget, MentionsInboxState, QuickSwitcherState, RoomState, SearchPanelState,
    ThreadPanelState,
};

#[cfg(test)]
mod tests;
