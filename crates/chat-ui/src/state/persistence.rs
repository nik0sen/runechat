// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

use std::collections::HashMap;
use std::path::PathBuf;

use super::{GifItem, SIDEBAR_WIDTH_MAX, SIDEBAR_WIDTH_MIN};

pub fn data_dir_path() -> PathBuf {
    let base = std::env::var("XDG_DATA_HOME")
        .ok()
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_owned());
            PathBuf::from(home).join(".local").join("share")
        });
    base.join("runechat")
}

pub fn gif_favorites_path() -> PathBuf {
    data_dir_path().join("gif_favorites.json")
}

pub fn drafts_path() -> PathBuf {
    data_dir_path().join("drafts.json")
}

pub(super) fn load_drafts() -> HashMap<String, String> {
    std::fs::read_to_string(drafts_path())
        .ok()
        .and_then(|s| serde_json::from_str::<HashMap<String, String>>(&s).ok())
        .unwrap_or_default()
}

pub fn save_drafts_sync(drafts: &HashMap<String, String>) {
    let path = drafts_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(drafts) {
        let _ = std::fs::write(path, json);
    }
}

pub(super) fn load_gif_favorites() -> Vec<GifItem> {
    let path = gif_favorites_path();
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str::<Vec<GifItem>>(&s).ok())
        .unwrap_or_default()
}

pub fn save_gif_favorites(items: &[GifItem]) {
    let path = gif_favorites_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(items) {
        let _ = std::fs::write(path, json);
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
struct LayoutPrefsFile {
    pub(super) sidebar_width: f32,
    #[serde(default)]
    sidebar_sort: Option<String>,
}

pub(super) struct LoadedLayoutPrefs {
    pub(super) sidebar_width: Option<f32>,
    pub(super) sidebar_sort: chat_state::SidebarSortOrder,
}

pub fn layout_prefs_path() -> PathBuf {
    data_dir_path().join("layout.json")
}

pub(super) fn load_layout_prefs() -> LoadedLayoutPrefs {
    let Some(raw) = std::fs::read_to_string(layout_prefs_path()).ok() else {
        return LoadedLayoutPrefs {
            sidebar_width: None,
            sidebar_sort: chat_state::SidebarSortOrder::default(),
        };
    };
    let Some(prefs) = serde_json::from_str::<LayoutPrefsFile>(&raw).ok() else {
        return LoadedLayoutPrefs {
            sidebar_width: None,
            sidebar_sort: chat_state::SidebarSortOrder::default(),
        };
    };
    let sidebar_width = (prefs.sidebar_width.is_finite()
        && (SIDEBAR_WIDTH_MIN..=SIDEBAR_WIDTH_MAX).contains(&prefs.sidebar_width))
    .then_some(prefs.sidebar_width.round());
    let sidebar_sort = prefs
        .sidebar_sort
        .as_deref()
        .and_then(chat_state::SidebarSortOrder::parse)
        .unwrap_or_default();
    LoadedLayoutPrefs {
        sidebar_width,
        sidebar_sort,
    }
}

pub fn save_layout_prefs_sync(sidebar_width: f32, sidebar_sort: chat_state::SidebarSortOrder) {
    let path = layout_prefs_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let payload = LayoutPrefsFile {
        sidebar_width: sidebar_width
            .round()
            .clamp(SIDEBAR_WIDTH_MIN, SIDEBAR_WIDTH_MAX),
        sidebar_sort: Some(sidebar_sort.as_str().to_owned()),
    };
    if let Ok(json) = serde_json::to_string_pretty(&payload) {
        let _ = std::fs::write(path, json);
    }
}

pub fn format_video_secs(secs: f64) -> String {
    if !secs.is_finite() || secs <= 0.0 {
        return "0:00".to_owned();
    }
    let total = secs.floor() as u64;
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}
