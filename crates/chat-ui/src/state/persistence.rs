// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use tracing::warn;

use super::{GifItem, SIDEBAR_WIDTH_MAX, SIDEBAR_WIDTH_MIN};

static ATOMIC_TMP_SEQ: AtomicU64 = AtomicU64::new(1);

/// Resolves the per-user private data directory (`$XDG_DATA_HOME/runechat`,
/// `$HOME/.local/share/runechat`, or `%LOCALAPPDATA%/runechat` / `%USERPROFILE%/AppData/Local/runechat`).
/// Returns `None` rather than falling back to shared world-writable `/tmp`.
pub fn data_dir_path() -> Option<PathBuf> {
    if let Ok(xdg) = std::env::var("XDG_DATA_HOME")
        && !xdg.is_empty()
    {
        return Some(PathBuf::from(xdg).join("runechat"));
    }
    if let Ok(home) = std::env::var("HOME")
        && !home.is_empty()
    {
        return Some(PathBuf::from(home).join(".local").join("share").join("runechat"));
    }
    if let Ok(local_app_data) = std::env::var("LOCALAPPDATA")
        && !local_app_data.is_empty()
    {
        return Some(PathBuf::from(local_app_data).join("runechat"));
    }
    if let Ok(user_profile) = std::env::var("USERPROFILE")
        && !user_profile.is_empty()
    {
        return Some(
            PathBuf::from(user_profile)
                .join("AppData")
                .join("Local")
                .join("runechat"),
        );
    }
    None
}

/// Atomically writes `contents` to `path` with `0600` permissions (on Unix) via a
/// same-directory temporary file and `fs::rename`, preventing truncated writes and
/// world-readable config/draft files.
pub fn write_private_atomic(path: &Path, contents: &[u8]) -> std::io::Result<()> {
    let Some(parent) = path.parent() else {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "path has no parent directory",
        ));
    };
    if !parent.exists() {
        std::fs::create_dir_all(parent)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700));
        }
    }
    let pid = std::process::id();
    let seq = ATOMIC_TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("state");
    let tmp_path = parent.join(format!(".{file_name}.tmp.{pid}.{seq}"));

    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut file = opts.open(&tmp_path)?;
    if let Err(e) = file.write_all(contents).and_then(|()| file.sync_all()) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(e);
    }
    drop(file);
    if let Err(e) = std::fs::rename(&tmp_path, path) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(e);
    }
    Ok(())
}

pub fn gif_favorites_path() -> Option<PathBuf> {
    Some(data_dir_path()?.join("gif_favorites.json"))
}

pub fn drafts_path() -> Option<PathBuf> {
    Some(data_dir_path()?.join("drafts.json"))
}

pub(super) fn load_drafts() -> HashMap<String, String> {
    let Some(path) = drafts_path() else {
        return HashMap::new();
    };
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return HashMap::new();
    };
    match serde_json::from_str::<HashMap<String, String>>(&raw) {
        Ok(map) => map,
        Err(e) => {
            warn!(path = %path.display(), error = %e, "failed to parse drafts.json; using defaults");
            HashMap::new()
        }
    }
}

pub fn save_drafts_sync(drafts: &HashMap<String, String>) {
    let Some(path) = drafts_path() else {
        return;
    };
    if let Ok(json) = serde_json::to_string_pretty(drafts)
        && let Err(e) = write_private_atomic(&path, json.as_bytes())
    {
        warn!(path = %path.display(), error = %e, "failed to save drafts.json");
    }
}

pub(super) fn load_gif_favorites() -> Vec<GifItem> {
    let Some(path) = gif_favorites_path() else {
        return Vec::new();
    };
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return Vec::new();
    };
    match serde_json::from_str::<Vec<GifItem>>(&raw) {
        Ok(items) => items,
        Err(e) => {
            warn!(path = %path.display(), error = %e, "failed to parse gif_favorites.json; using defaults");
            Vec::new()
        }
    }
}

pub fn save_gif_favorites(items: &[GifItem]) {
    let Some(path) = gif_favorites_path() else {
        return;
    };
    if let Ok(json) = serde_json::to_string_pretty(items)
        && let Err(e) = write_private_atomic(&path, json.as_bytes())
    {
        warn!(path = %path.display(), error = %e, "failed to save gif_favorites.json");
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
struct LayoutPrefsFile {
    pub(super) sidebar_width: f32,
    #[serde(default)]
    sidebar_sort: Option<String>,
    #[serde(default)]
    spaces_rail_collapsed: bool,
}

pub(super) struct LoadedLayoutPrefs {
    pub(super) sidebar_width: Option<f32>,
    pub(super) sidebar_sort: chat_state::SidebarSortOrder,
    pub(super) spaces_rail_collapsed: bool,
}

pub fn layout_prefs_path() -> Option<PathBuf> {
    Some(data_dir_path()?.join("layout.json"))
}

pub(super) fn load_layout_prefs() -> LoadedLayoutPrefs {
    let default_prefs = || LoadedLayoutPrefs {
        sidebar_width: None,
        sidebar_sort: chat_state::SidebarSortOrder::default(),
        spaces_rail_collapsed: false,
    };
    #[cfg(test)]
    {
        default_prefs()
    }
    #[cfg(not(test))]
    {
        let Some(path) = layout_prefs_path() else {
            return default_prefs();
        };
        let Ok(raw) = std::fs::read_to_string(&path) else {
            return default_prefs();
        };
        let prefs = match serde_json::from_str::<LayoutPrefsFile>(&raw) {
            Ok(p) => p,
            Err(e) => {
                warn!(path = %path.display(), error = %e, "failed to parse layout.json; using defaults");
                return default_prefs();
            }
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
            spaces_rail_collapsed: prefs.spaces_rail_collapsed,
        }
    }
}

pub fn save_layout_prefs_sync(
    sidebar_width: f32,
    sidebar_sort: chat_state::SidebarSortOrder,
    spaces_rail_collapsed: bool,
) {
    let Some(path) = layout_prefs_path() else {
        return;
    };
    let payload = LayoutPrefsFile {
        sidebar_width: sidebar_width
            .round()
            .clamp(SIDEBAR_WIDTH_MIN, SIDEBAR_WIDTH_MAX),
        sidebar_sort: Some(sidebar_sort.as_str().to_owned()),
        spaces_rail_collapsed,
    };
    if let Ok(json) = serde_json::to_string_pretty(&payload)
        && let Err(e) = write_private_atomic(&path, json.as_bytes())
    {
        warn!(path = %path.display(), error = %e, "failed to save layout.json");
    }
}

#[derive(serde::Serialize, serde::Deserialize, Default)]
struct EmojiPrefsFile {
    #[serde(default)]
    skin_tone: u8,
    #[serde(default)]
    frecency: HashMap<String, f64>,
}

pub fn emoji_prefs_path() -> Option<PathBuf> {
    Some(data_dir_path()?.join("emoji_prefs.json"))
}

pub(super) fn load_emoji_prefs() -> (u8, HashMap<String, f64>) {
    #[cfg(test)]
    {
        (0, HashMap::new())
    }
    #[cfg(not(test))]
    {
        let Some(path) = emoji_prefs_path() else {
            return (0, HashMap::new());
        };
        let Ok(raw) = std::fs::read_to_string(&path) else {
            return (0, HashMap::new());
        };
        match serde_json::from_str::<EmojiPrefsFile>(&raw) {
            Ok(p) => (p.skin_tone.min(5), p.frecency),
            Err(e) => {
                warn!(path = %path.display(), error = %e, "failed to parse emoji_prefs.json; using defaults");
                (0, HashMap::new())
            }
        }
    }
}

pub fn save_emoji_prefs_sync(skin_tone: u8, frecency: &HashMap<String, f64>) {
    let Some(path) = emoji_prefs_path() else {
        return;
    };
    let payload = EmojiPrefsFile {
        skin_tone: skin_tone.min(5),
        frecency: frecency.clone(),
    };
    if let Ok(json) = serde_json::to_string_pretty(&payload)
        && let Err(e) = write_private_atomic(&path, json.as_bytes())
    {
        warn!(path = %path.display(), error = %e, "failed to save emoji_prefs.json");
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
