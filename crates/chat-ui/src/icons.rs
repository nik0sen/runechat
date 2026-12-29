// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE
//
// Third-Party Notice: Embedded 24x24 UI icon path geometry is derived from Lucide
// (ISC License, Copyright (c) Lucide Contributors; portions from Feather, MIT License,
// Copyright (c) Cole Bemis) and simplified bridge marks (CC0-1.0). Third-party icon
// geometry remains under its respective upstream licenses (see THIRD_PARTY_NOTICES.md)
// and is not relicensed under MITNC-1.1.

//! Crisp monochrome 24×24 vector icons rendered via Rune's GPU glyph atlas.
//!
//! Every icon uses `rune::Icon` static descriptors (zero heap allocations, zero locks,
//! HiDPI-sharp AAA rasterization, runtime-tinted via `.color(...)` in dark & light themes).

use rune::tok::motion;
use rune::{Color, El, Icon, Tx, el, icon, row, text};

use crate::state::UiState;
use crate::theme::{Palette, TYPE_BODY};

macro_rules! lucide_icon {
    ($ident:ident, $name:literal, $paths:literal) => {
        pub static $ident: Icon = Icon {
            name: $name,
            view: 24.0,
            body: concat!(
                r#"<g fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">"#,
                $paths,
                r#"</g>"#
            ),
        };
    };
}

macro_rules! filled_icon {
    ($ident:ident, $name:literal, $body:literal) => {
        pub static $ident: Icon = Icon {
            name: $name,
            view: 24.0,
            body: $body,
        };
    };
}

// Navigation & Space Rail
lucide_icon!(
    MESSAGES_SQUARE,
    "messages-square",
    r#"<path d="M14 9a2 2 0 0 1-2 2H6l-4 4V4a2 2 0 0 1 2-2h8a2 2 0 0 1 2 2z"/><path d="M18 9h2a2 2 0 0 1 2 2v11l-4-4h-6a2 2 0 0 1-2-2v-1"/>"#
);
lucide_icon!(
    USER,
    "user",
    r#"<path d="M19 21v-2a4 4 0 0 0-4-4H9a4 4 0 0 0-4 4v2"/><circle cx="12" cy="7" r="4"/>"#
);
lucide_icon!(
    MAIL_UNREAD,
    "mail-unread",
    r#"<path d="M22 10.5V17a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2h9.5"/><path d="m22 10-8.97 5.7a1.94 1.94 0 0 1-2.06 0L2 10"/><circle cx="19" cy="5" r="3" fill="currentColor" stroke="none"/>"#
);
lucide_icon!(
    AT_SIGN,
    "at-sign",
    r#"<circle cx="12" cy="12" r="4"/><path d="M16 8v5a3 3 0 0 0 6 0v-1a10 10 0 1 0-4 8"/>"#
);
lucide_icon!(
    LAYOUT_GRID,
    "layout-grid",
    r#"<rect width="7" height="7" x="3" y="3" rx="1.5"/><rect width="7" height="7" x="14" y="3" rx="1.5"/><rect width="7" height="7" x="14" y="14" rx="1.5"/><rect width="7" height="7" x="3" y="14" rx="1.5"/>"#
);
lucide_icon!(
    SEARCH,
    "search",
    r#"<circle cx="11" cy="11" r="7.5"/><path d="m20.5 20.5-4.2-4.2"/>"#
);
lucide_icon!(
    SETTINGS,
    "settings",
    r#"<circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 0 1-4 0v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06A1.65 1.65 0 0 0 4.68 15a1.65 1.65 0 0 0-1.51-1H3a2 2 0 0 1 0-4h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06A1.65 1.65 0 0 0 9 4.68a1.65 1.65 0 0 0 1-1.51V3a2 2 0 0 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06A1.65 1.65 0 0 0 19.4 9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 0 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z"/>"#
);

// Sidebar, Folders & Panels
lucide_icon!(
    FOLDER,
    "folder",
    r#"<path d="M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z"/>"#
);
lucide_icon!(
    FOLDERS,
    "folders",
    r#"<path d="M20 17a2 2 0 0 0 2-2V9a2 2 0 0 0-2-2h-3.9a2 2 0 0 1-1.69-.9l-.81-1.2a2 2 0 0 0-1.67-.9H8a2 2 0 0 0-2 2v9a2 2 0 0 0 2 2Z"/><path d="M2 8v11a2 2 0 0 0 2 2h14"/>"#
);
lucide_icon!(
    SQUARE_PEN,
    "square-pen",
    r#"<path d="M12 3H5a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2v-7"/><path d="M18.375 2.625a2.121 2.121 0 1 1 3 3L12 15l-4 1 1-4Z"/>"#
);
lucide_icon!(
    PANEL_LEFT,
    "panel-left",
    r#"<rect width="18" height="18" x="3" y="3" rx="2"/><path d="M9 3v18"/>"#
);
lucide_icon!(
    SPACES_RAIL,
    "rail-toggle",
    r#"<circle cx="5.5" cy="6.5" r="1.5" fill="currentColor" stroke="none"/><circle cx="5.5" cy="12" r="1.5" fill="currentColor" stroke="none"/><circle cx="5.5" cy="17.5" r="1.5" fill="currentColor" stroke="none"/><path d="M10.5 4v16"/><path d="M14.5 8h6"/><path d="M14.5 12h6"/><path d="M14.5 16h4"/>"#
);
lucide_icon!(
    PHONE,
    "phone",
    r#"<path d="M22 16.92v3a2 2 0 0 1-2.18 2 19.79 19.79 0 0 1-8.63-3.07 19.5 19.5 0 0 1-6-6 19.79 19.79 0 0 1-3.07-8.67A2 2 0 0 1 4.11 2h3a2 2 0 0 1 2 1.72 12.84 12.84 0 0 0 .7 2.81 2 2 0 0 1-.45 2.11L8.09 9.91a16 16 0 0 0 6 6l1.27-1.27a2 2 0 0 1 2.11-.45 12.84 12.84 0 0 0 2.81.7A2 2 0 0 1 22 16.92z"/>"#
);
lucide_icon!(
    PLUS,
    "plus",
    r#"<path d="M5 12h14"/><path d="M12 5v14"/>"#
);
lucide_icon!(
    MINUS,
    "minus",
    r#"<path d="M5 12h14"/>"#
);
lucide_icon!(
    X,
    "x",
    r#"<path d="M18 6 6 18"/><path d="m6 6 12 12"/>"#
);
lucide_icon!(
    CHEVRON_LEFT,
    "chevron-left",
    r#"<path d="m15 18-6-6 6-6"/>"#
);
lucide_icon!(
    CHEVRON_RIGHT,
    "chevron-right",
    r#"<path d="m9 18 6-6-6-6"/>"#
);
lucide_icon!(
    CHEVRON_DOWN,
    "chevron-down",
    r#"<path d="m6 9 6 6 6-6"/>"#
);
lucide_icon!(
    CHEVRON_UP,
    "chevron-up",
    r#"<path d="m18 15-6-6-6 6"/>"#
);
lucide_icon!(
    ARROW_DOWN,
    "arrow-down",
    r#"<path d="M12 5v14"/><path d="m19 12-7 7-7-7"/>"#
);
lucide_icon!(
    ARROW_UP,
    "arrow-up",
    r#"<path d="m5 12 7-7 7 7"/><path d="M12 19V5"/>"#
);
lucide_icon!(
    ARROW_UP_RIGHT,
    "arrow-up-right",
    r#"<path d="M7 7h10v10"/><path d="M7 17 17 7"/>"#
);
lucide_icon!(
    ARROW_UP_DOWN,
    "arrow-up-down",
    r#"<path d="m21 16-4 4-4-4"/><path d="M17 20V4"/><path d="m3 8 4-4 4 4"/><path d="M7 4v16"/>"#
);

// Notifications, Stars, Info, Menus
lucide_icon!(
    STAR,
    "star",
    r#"<polygon points="12 2 15.09 8.26 22 9.27 17 14.14 18.18 21.02 12 17.77 5.82 21.02 7 14.14 2 9.27 8.91 8.26 12 2"/>"#
);
filled_icon!(
    STAR_FILLED,
    "star-filled",
    r#"<polygon fill="currentColor" points="12 2 15.09 8.26 22 9.27 17 14.14 18.18 21.02 12 17.77 5.82 21.02 7 14.14 2 9.27 8.91 8.26 12 2"/>"#
);
lucide_icon!(
    BELL,
    "bell",
    r#"<path d="M6 8a6 6 0 0 1 12 0c0 7 3 9 3 9H3s3-2 3-9"/><path d="M10.3 21a1.94 1.94 0 0 0 3.4 0"/>"#
);
lucide_icon!(
    BELL_OFF,
    "bell-off",
    r#"<path d="M8.7 3A6 6 0 0 1 18 8a21.3 21.3 0 0 0 .6 5"/><path d="M17 17H3s3-2 3-9a4.67 4.67 0 0 1 .3-1.7"/><path d="M10.3 21a1.94 1.94 0 0 0 3.4 0"/><path d="m2 2 20 20"/>"#
);
lucide_icon!(
    INFO,
    "info",
    r#"<circle cx="12" cy="12" r="9.5"/><path d="M12 16v-4"/><path d="M12 8h.01"/>"#
);
lucide_icon!(
    ELLIPSIS,
    "ellipsis",
    r#"<circle cx="12" cy="12" r="1.2" fill="currentColor"/><circle cx="19" cy="12" r="1.2" fill="currentColor"/><circle cx="5" cy="12" r="1.2" fill="currentColor"/>"#
);

// Messaging Actions
lucide_icon!(
    PIN,
    "pin",
    r#"<path d="M12 17v5"/><path d="M9 10.76a2 2 0 0 1-1.11 1.79l-1.78.9A2 2 0 0 0 5 15.24V16a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1v-.76a2 2 0 0 0-1.11-1.79l-1.78-.9A2 2 0 0 1 15 10.76V7a1 1 0 0 1 1-1 2 2 0 0 0 0-4H8a2 2 0 0 0 0 4 1 1 0 0 1 1 1z"/>"#
);
lucide_icon!(
    PIN_OFF,
    "pin-off",
    r#"<path d="M12 17v5"/><path d="M15 9.34V7a1 1 0 0 1 1-1 2 2 0 0 0 0-4H7.89"/><path d="m2 2 20 20"/><path d="M9 9v1.76a2 2 0 0 1-1.11 1.79l-1.78.9A2 2 0 0 0 5 15.24V16a1 1 0 0 0 1 1h11"/>"#
);
lucide_icon!(
    REPLY,
    "reply",
    r#"<polyline points="9 17 4 12 9 7"/><path d="M20 18v-2a4 4 0 0 0-4-4H4"/>"#
);
lucide_icon!(
    FORWARD,
    "forward",
    r#"<polyline points="15 17 20 12 15 7"/><path d="M4 18v-2a4 4 0 0 1 4-4h12"/>"#
);
lucide_icon!(
    MESSAGE_SQUARE,
    "message-square",
    r#"<path d="M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z"/>"#
);
lucide_icon!(
    MESSAGE_SQUARE_TEXT,
    "message-square-text",
    r#"<path d="M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z"/><path d="M13 8H7"/><path d="M17 12H7"/>"#
);
lucide_icon!(
    SMILE,
    "smile",
    r#"<circle cx="12" cy="12" r="9.5"/><path d="M8.5 14.5s1.5 2 3.5 2 3.5-2 3.5-2"/><line x1="9" x2="9.01" y1="9.5" y2="9.5"/><line x1="15" x2="15.01" y1="9.5" y2="9.5"/>"#
);
lucide_icon!(
    SMILE_PLUS,
    "smile-plus",
    r#"<path d="M22 11v1a10 10 0 1 1-9-10"/><path d="M8 14s1.5 2 4 2 4-2 4-2"/><line x1="9" x2="9.01" y1="9" y2="9"/><line x1="15" x2="15.01" y1="9" y2="9"/><path d="M16 5h6"/><path d="M19 2v6"/>"#
);
lucide_icon!(
    PENCIL,
    "pencil",
    r#"<path d="M21.174 6.812a1 1 0 0 0-3.986-3.987L3.842 16.174a2 2 0 0 0-.5.83l-1.321 4.352a.5.5 0 0 0 .623.622l4.353-1.32a2 2 0 0 0 .83-.497z"/><path d="m15 5 4 4"/>"#
);
lucide_icon!(
    COPY,
    "copy",
    r#"<rect width="13" height="13" x="9" y="9" rx="2" ry="2"/><path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"/>"#
);
lucide_icon!(
    LINK,
    "link",
    r#"<path d="M10 13a5 5 0 0 0 7.54.54l3-3a5 5 0 0 0-7.07-7.07l-1.72 1.71"/><path d="M14 11a5 5 0 0 0-7.54-.54l-3 3a5 5 0 0 0 7.07 7.07l1.71-1.71"/>"#
);
lucide_icon!(
    CODE,
    "code",
    r#"<polyline points="16 18 22 12 16 6"/><polyline points="8 6 2 12 8 18"/>"#
);
lucide_icon!(
    HISTORY,
    "history",
    r#"<path d="M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8"/><path d="M3 3v5h5"/><path d="M12 7v5l4 2"/>"#
);
lucide_icon!(
    TRASH_2,
    "trash-2",
    r#"<path d="M3 6h18"/><path d="M19 6v14c0 1-1 2-2 2H7c-1 0-2-1-2-2V6"/><path d="M8 6V4c0-1 1-2 2-2h4c1 0 2 1 2 2v2"/><line x1="10" x2="10" y1="11" y2="17"/><line x1="14" x2="14" y1="11" y2="17"/>"#
);
lucide_icon!(
    LOG_OUT,
    "log-out",
    r#"<path d="M9 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h4"/><polyline points="16 17 21 12 16 7"/><line x1="21" x2="9" y1="12" y2="12"/>"#
);
lucide_icon!(
    CHECK,
    "check",
    r#"<path d="M20 6 9 17l-5-5"/>"#
);
lucide_icon!(
    CHECK_CHECK,
    "check-check",
    r#"<path d="M18 6 7 17l-5-5"/><path d="m22 10-7.5 7.5L13 16"/>"#
);
lucide_icon!(
    CHECK_CIRCLE_2,
    "check-circle-2",
    r#"<circle cx="12" cy="12" r="9.5"/><path d="m9 12 2 2 4-4"/>"#
);
lucide_icon!(
    CIRCLE,
    "circle",
    r#"<circle cx="12" cy="12" r="9.5"/>"#
);
lucide_icon!(
    CIRCLE_DOT,
    "circle-dot",
    r#"<circle cx="12" cy="12" r="9.5"/><circle cx="12" cy="12" r="3" fill="currentColor" stroke="none"/>"#
);
lucide_icon!(
    PICTURE_IN_PICTURE_2,
    "picture-in-picture-2",
    r#"<path d="M21 9V6a2 2 0 0 0-2-2H4a2 2 0 0 0-2 2v10c0 1.1.9 2 2 2h4"/><rect width="10" height="7" x="12" y="13" rx="2"/>"#
);
lucide_icon!(
    PICTURE_IN_PICTURE_OFF,
    "picture-in-picture-off",
    r#"<path d="M21 9V6a2 2 0 0 0-2-2H9"/><path d="M2 8v8c0 1.1.9 2 2 2h4"/><rect width="10" height="7" x="12" y="13" rx="2"/><path d="m2 2 20 20"/>"#
);

// Composer & Media
lucide_icon!(
    PAPERCLIP,
    "paperclip",
    r#"<path d="m21.44 11.05-9.19 9.19a6 6 0 0 1-8.49-8.49l8.57-8.57A4 4 0 1 1 18 8.84l-8.59 8.57a2 2 0 0 1-2.83-2.83l8.49-8.48"/>"#
);
lucide_icon!(
    MIC,
    "mic",
    r#"<path d="M12 2a3 3 0 0 0-3 3v7a3 3 0 0 0 6 0V5a3 3 0 0 0-3-3Z"/><path d="M19 10v2a7 7 0 0 1-14 0v-2"/><line x1="12" x2="12" y1="19" y2="22"/>"#
);
lucide_icon!(
    SEND_HORIZONTAL,
    "send-horizontal",
    r#"<path d="m3 3 3 9-3 9 19-9Z"/><path d="M6 12h16"/>"#
);
lucide_icon!(
    IMAGE,
    "image",
    r#"<rect width="18" height="18" x="3" y="3" rx="2" ry="2"/><circle cx="9" cy="9" r="2"/><path d="m21 15-3.086-3.086a2 2 0 0 0-2.828 0L6 21"/>"#
);
lucide_icon!(
    IMAGE_OFF,
    "image-off",
    r#"<line x1="2" x2="22" y1="2" y2="22"/><path d="M10.41 10.41a2 2 0 1 1-2.83-2.83"/><line x1="13.5" x2="6" y1="13.5" y2="21"/><path d="M3.59 3.59A1.99 1.99 0 0 0 3 5v14a2 2 0 0 0 2 2h14c.55 0 1.052-.22 1.41-.59"/><path d="M21 15V5a2 2 0 0 0-2-2H9"/>"#
);
lucide_icon!(
    FILM,
    "film",
    r#"<rect width="18" height="18" x="3" y="3" rx="2"/><path d="M7 3v18"/><path d="M3 7.5h4"/><path d="M3 12h18"/><path d="M3 16.5h4"/><path d="M17 3v18"/><path d="M17 7.5h4"/><path d="M17 16.5h4"/>"#
);
lucide_icon!(
    FILE_TEXT,
    "file-text",
    r#"<path d="M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7Z"/><path d="M14 2v4a2 2 0 0 0 2 2h4"/><path d="M10 9H8"/><path d="M16 13H8"/><path d="M16 17H8"/>"#
);
lucide_icon!(
    DOWNLOAD,
    "download",
    r#"<path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><polyline points="7 10 12 15 17 10"/><line x1="12" x2="12" y1="15" y2="3"/>"#
);
lucide_icon!(
    MAP_PIN,
    "map-pin",
    r#"<path d="M20 10c0 6-8 12-8 12s-8-6-8-12a8 8 0 0 1 16 0Z"/><circle cx="12" cy="10" r="3"/>"#
);
lucide_icon!(
    BAR_CHART_2,
    "bar-chart-2",
    r#"<line x1="18" x2="18" y1="20" y2="10"/><line x1="12" x2="12" y1="20" y2="4"/><line x1="6" x2="6" y1="20" y2="14"/>"#
);
lucide_icon!(
    TIMER,
    "timer",
    r#"<line x1="10" x2="14" y1="2" y2="2"/><line x1="12" x2="15" y1="14" y2="11"/><circle cx="12" cy="14" r="8"/>"#
);
lucide_icon!(
    LOADER,
    "loader",
    r#"<path d="M12 2v4"/><path d="m16.2 7.8 2.9-2.9"/><path d="M18 12h4"/><path d="m16.2 16.2 2.9 2.9"/><path d="M12 18v4"/><path d="m4.9 19.1 2.9-2.9"/><path d="M2 12h4"/><path d="m4.9 4.9 2.9 2.9"/>"#
);
filled_icon!(
    PLAY_FILLED,
    "play-filled",
    r#"<polygon fill="currentColor" points="7 4 20 12 7 20 7 4"/>"#
);
filled_icon!(
    PAUSE_FILLED,
    "pause-filled",
    r#"<rect fill="currentColor" x="6" y="4" width="4" height="16" rx="1"/><rect fill="currentColor" x="14" y="4" width="4" height="16" rx="1"/>"#
);
lucide_icon!(
    MAXIMIZE_2,
    "maximize-2",
    r#"<polyline points="15 3 21 3 21 9"/><polyline points="9 21 3 21 3 15"/><line x1="21" x2="14" y1="3" y2="10"/><line x1="3" x2="10" y1="21" y2="14"/>"#
);
lucide_icon!(
    MINIMIZE_2,
    "minimize-2",
    r#"<polyline points="4 14 10 14 10 20"/><polyline points="20 10 14 10 14 4"/><line x1="14" x2="21" y1="10" y2="3"/><line x1="3" x2="10" y1="21" y2="14"/>"#
);
lucide_icon!(
    VOLUME_2,
    "volume-2",
    r#"<polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5"/><path d="M15.54 8.46a5 5 0 0 1 0 7.07"/><path d="M19.07 4.93a10 10 0 0 1 0 14.14"/>"#
);
lucide_icon!(
    VOLUME_X,
    "volume-x",
    r#"<polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5"/><line x1="22" x2="16" y1="9" y2="15"/><line x1="16" x2="22" y1="9" y2="15"/>"#
);
lucide_icon!(
    REPEAT,
    "repeat",
    r#"<path d="m17 2 4 4-4 4"/><path d="M3 11v-1a4 4 0 0 1 4-4h14"/><path d="m7 22-4-4 4-4"/><path d="M21 13v1a4 4 0 0 1-4 4H3"/>"#
);

// Security, Spaces & Lists
lucide_icon!(
    LOCK,
    "lock",
    r#"<rect width="18" height="11" x="3" y="11" rx="2" ry="2"/><path d="M7 11V7a5 5 0 0 1 10 0v4"/>"#
);
lucide_icon!(
    LOCK_OPEN,
    "lock-open",
    r#"<rect width="18" height="11" x="3" y="11" rx="2" ry="2"/><path d="M7 11V7a5 5 0 0 1 9.9-1"/>"#
);
lucide_icon!(
    SHIELD_CHECK,
    "shield-check",
    r#"<path d="M20 13c0 5-3.5 7.5-7.66 8.95a1 1 0 0 1-.67-.01C7.5 20.5 4 18 4 13V6a1 1 0 0 1 1-1c2 0 4.5-1.2 6.24-2.72a1.17 1.17 0 0 1 1.52 0C14.51 3.81 17 5 19 5a1 1 0 0 1 1 1z"/><path d="m9 12 2 2 4-4"/>"#
);
lucide_icon!(
    EYE,
    "eye",
    r#"<path d="M2 12s3-7 10-7 10 7 10 7-3 7-10 7-10-7-10-7Z"/><circle cx="12" cy="12" r="3"/>"#
);
lucide_icon!(
    EYE_OFF,
    "eye-off",
    r#"<path d="M9.88 9.88a3 3 0 1 0 4.24 4.24"/><path d="M10.73 5.08A10.43 10.43 0 0 1 12 5c7 0 10 7 10 7a13.16 13.16 0 0 1-1.67 2.68"/><path d="M6.61 6.61A13.526 13.526 0 0 0 2 12s3 7 10 7a9.74 9.74 0 0 0 5.39-1.61"/><line x1="2" x2="22" y1="2" y2="22"/>"#
);
lucide_icon!(
    LIST_CHECKS,
    "list-checks",
    r#"<path d="m3 17 2 2 4-4"/><path d="m3 7 2 2 4-4"/><path d="M13 6h8"/><path d="M13 12h8"/><path d="M13 18h8"/>"#
);
lucide_icon!(
    LIST,
    "list",
    r#"<line x1="8" x2="21" y1="6" y2="6"/><line x1="8" x2="21" y1="12" y2="12"/><line x1="8" x2="21" y1="18" y2="18"/><line x1="3" x2="3.01" y1="6" y2="6"/><line x1="3" x2="3.01" y1="12" y2="12"/><line x1="3" x2="3.01" y1="18" y2="18"/>"#
);
lucide_icon!(
    LIST_ORDERED,
    "list-ordered",
    r#"<line x1="10" x2="21" y1="6" y2="6"/><line x1="10" x2="21" y1="12" y2="12"/><line x1="10" x2="21" y1="18" y2="18"/><path d="M4 6h1v4"/><path d="M4 10h2"/><path d="M6 18H4c0-1 2-2 2-3s-1-1.5-2-1"/>"#
);
lucide_icon!(
    QUOTE,
    "quote",
    r#"<path d="M16 3a2 2 0 0 0-2 2v6a2 2 0 0 0 2 2 1 1 0 0 1 1 1v1a2 2 0 0 1-2 2 1 1 0 0 0-1 1v2a1 1 0 0 0 1 1 6 6 0 0 0 6-6V5a2 2 0 0 0-2-2z"/><path d="M5 3a2 2 0 0 0-2 2v6a2 2 0 0 0 2 2 1 1 0 0 1 1 1v1a2 2 0 0 1-2 2 1 1 0 0 0-1 1v2a1 1 0 0 0 1 1 6 6 0 0 0 6-6V5a2 2 0 0 0-2-2z"/>"#
);
lucide_icon!(
    COLUMNS_2,
    "columns-2",
    r#"<rect width="18" height="18" x="3" y="3" rx="2"/><path d="M12 3v18"/>"#
);
lucide_icon!(
    REFRESH_CW,
    "refresh-cw",
    r#"<path d="M3 12a9 9 0 0 1 9-9 9.75 9.75 0 0 1 6.74 2.74L21 8"/><path d="M21 3v5h-5"/><path d="M21 12a9 9 0 0 1-9 9 9.75 9.75 0 0 1-6.74-2.74L3 16"/><path d="M8 16H3v5"/>"#
);
lucide_icon!(
    SPARKLES,
    "sparkles",
    r#"<path d="M9.937 15.5A2 2 0 0 0 8.5 14.063l-6.135-1.582a.5.5 0 0 1 0-.962L8.5 9.936A2 2 0 0 0 9.937 8.5l1.582-6.135a.5.5 0 0 1 .963 0L14.063 8.5A2 2 0 0 0 15.5 9.937l6.135 1.581a.5.5 0 0 1 0 .964L15.5 14.063a2 2 0 0 0-1.437 1.437l-1.582 6.135a.5.5 0 0 1-.963 0z"/><path d="M20 3v4"/><path d="M22 5h-4"/>"#
);
lucide_icon!(
    FLAME,
    "flame",
    r#"<path d="M8.5 14.5A2.5 2.5 0 0 0 11 12c0-1.38-.5-2-1-3-1.072-2.143-.224-4.054 2-6 .5 2.5 2 4.9 4 6.5 2 1.6 3 3.5 3 5.5a7 7 0 1 1-14 0c0-1.153.433-2.294 1-3a2.5 2.5 0 0 0 2.5 2.5z"/>"#
);

// Crisp vector bridge marks for circular avatar corner badges
filled_icon!(
    BRAND_WHATSAPP,
    "brand-whatsapp",
    r#"<path fill="currentColor" d="M12.04 2C6.58 2 2.13 6.45 2.13 11.91c0 1.75.46 3.45 1.32 4.95L2.05 22l5.25-1.38c1.45.79 3.08 1.21 4.74 1.21 5.46 0 9.91-4.45 9.91-9.91C21.95 6.45 17.5 2 12.04 2zm5.78 14.04c-.24.68-1.41 1.3-1.95 1.38-.5.08-1.13.11-1.82-.11-.42-.13-.96-.31-1.65-.61-2.9-1.25-4.79-4.18-4.94-4.37-.14-.2-1.18-1.57-1.18-2.99 0-1.42.75-2.12 1.01-2.41.27-.29.58-.36.77-.36.19 0 .39 0 .56.01.18.01.42-.07.66.5.24.58.82 2.01.89 2.16.07.15.12.32.02.52-.1.2-.15.32-.29.49-.15.17-.31.38-.44.51-.15.14-.3.3-.13.59.17.29.76 1.25 1.63 2.02 1.12 1 2.06 1.31 2.35 1.46.29.15.46.12.63-.07.17-.19.72-.84.91-1.13.19-.29.39-.24.66-.14.27.1 1.7.8 1.99.95.29.14.48.22.55.34.07.12.07.7-.17 1.38z"/>"#
);
filled_icon!(
    BRAND_TELEGRAM,
    "brand-telegram",
    r#"<path fill="currentColor" d="M21.4 3.6 2.8 10.8c-1.2.5-1.2 1.2-.2 1.5l4.8 1.5 11.1-7c.5-.3 1-.1.6.2l-9 8.1-.3 4.9c.5 0 .7-.2 1-.5l2.4-2.3 4.9 3.6c.9.5 1.5.2 1.8-.8l3.2-15c.3-1.3-.5-1.9-1.7-1.4z"/>"#
);
lucide_icon!(
    BRAND_SIGNAL,
    "brand-signal",
    r#"<path d="M21 12a9 9 0 1 1-9-9"/><circle cx="12" cy="12" r="5"/>"#
);
lucide_icon!(
    BRAND_BRIDGE,
    "brand-bridge",
    r#"<path d="M10 13a5 5 0 0 0 7.54.54l3-3a5 5 0 0 0-7.07-7.07l-1.72 1.71"/><path d="M14 11a5 5 0 0 0-7.54-.54l-3 3a5 5 0 0 0 7.07 7.07l1.71-1.71"/>"#
);

/// Renders a crisp monochrome vector icon tinted with `color` at `size` logical points.
#[inline]
pub fn ui_icon(ic: &'static Icon, size: f32, color: Color) -> El {
    icon(ic, size).color(color)
}

/// Uniform square ghost icon button with clean hover and active states.
#[allow(clippy::too_many_arguments)]
pub fn icon_btn(
    key: &'static str,
    ic: &'static Icon,
    box_size: f32,
    icon_size: f32,
    active: bool,
    tint: Option<Color>,
    pal: &Palette,
    on_press: impl Fn(&mut UiState, &mut Tx) + 'static,
) -> El {
    let fg = tint.unwrap_or(if active { pal.accent } else { pal.fg_mid });
    let bg = if active {
        pal.tint(pal.accent, 0.14)
    } else {
        Color::TRANSPARENT
    };
    let mut btn = el()
        .key(key)
        .size(box_size, box_size)
        .center()
        .radius(pal.radii.control)
        .fill(bg)
        .hover_fill(if active {
            pal.tint(pal.accent, 0.22)
        } else {
            pal.bg_mid
        })
        .press_scale(0.94)
        .motion(motion::SNAP)
        .on_press(on_press)
        .child(ui_icon(ic, icon_size, fg));
    if pal.radii.control > 0.0 {
        btn = btn.continuous_corners();
    }
    btn
}

/// Structured context-menu row with a fixed 16px vector icon slot and restrained Normal/Danger tone.
pub fn menu_row(
    ic: &'static Icon,
    label: &str,
    danger: bool,
    pal: &Palette,
    on_press: impl Fn(&mut UiState, &mut Tx) + 'static,
) -> El {
    let icon_col = if danger { pal.red } else { pal.fg_muted };
    let text_col = if danger { pal.red } else { pal.fg };
    let hover_bg = if danger {
        pal.tint(pal.red, 0.14)
    } else {
        pal.bg_mid
    };
    let mut r = row()
        .w_full()
        .px(10.0)
        .py(7.0)
        .gap(10.0)
        .center_y()
        .radius(pal.radii.control)
        .hover_fill(hover_bg)
        .press_scale(0.985)
        .motion(motion::SNAP)
        .on_press(on_press)
        .child(el().size(16.0, 16.0).center().child(ui_icon(ic, 15.0, icon_col)))
        .child(text(label).font(TYPE_BODY).color(text_col));
    if pal.radii.control > 0.0 {
        r = r.continuous_corners();
    }
    r
}

/// Subtle 1px horizontal divider separating logical groups in menus.
pub fn menu_divider(pal: &Palette) -> El {
    el().w_full()
        .h(1.0)
        .my(3.0)
        .fill(pal.border_subtle)
}

/// Maps a detected `BridgeKind` to its canonical brand vector icon.
pub fn bridge_icon(bridge: &chat_state::BridgeKind) -> &'static Icon {
    match bridge {
        chat_state::BridgeKind::WhatsApp => &BRAND_WHATSAPP,
        chat_state::BridgeKind::Telegram => &BRAND_TELEGRAM,
        chat_state::BridgeKind::Signal => &BRAND_SIGNAL,
        _ => &BRAND_BRIDGE,
    }
}

/// Crisp 16×16 vector checkbox for folder/space pickers.
pub fn checkbox(checked: bool, pal: &Palette) -> El {
    let mut box_el = el()
        .size(16.0, 16.0)
        .center()
        .radius(pal.radii.micro)
        .fill(if checked { pal.accent } else { Color::TRANSPARENT })
        .border(
            1.2,
            if checked {
                pal.accent
            } else {
                pal.border_strong
            },
        );
    if checked {
        box_el = box_el.child(ui_icon(&CHECK, 11.0, pal.on_accent()));
    }
    box_el
}
