// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::mpsc;

use chat_ui::{ThemeConfig, UiState};
use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use rune::{AppHandle, ColorScheme};
use tracing::{debug, warn};

/// Watches existing theme parent directories (`~/.config/runechat/` and, if already present,
/// `~/.local/state/runeshell/`) for atomic `rename(2)` swaps and live-updates `UiState.theme`.
pub fn spawn_theme_watcher(handle: AppHandle<UiState>) {
    let candidates = [
        ThemeConfig::config_theme_path(),
        ThemeConfig::runeshell_theme_path(),
    ];
    let watch_dirs: Vec<PathBuf> = {
        let mut seen = HashSet::new();
        candidates
            .iter()
            .filter_map(|p| p.parent().map(std::path::Path::to_path_buf))
            .filter(|dir| dir.exists() && seen.insert(dir.clone()))
            .collect()
    };
    if watch_dirs.is_empty() {
        return;
    }

    std::thread::Builder::new()
        .name("runechat-theme-watch".into())
        .spawn(move || {
            let (tx, rx) = mpsc::channel::<notify::Result<Event>>();
            let mut watcher: RecommendedWatcher = match notify::recommended_watcher(tx) {
                Ok(w) => w,
                Err(e) => {
                    warn!("failed to start theme watcher: {e}");
                    return;
                }
            };
            let mut watched_any = false;
            for dir in &watch_dirs {
                match watcher.watch(dir, RecursiveMode::NonRecursive) {
                    Ok(()) => watched_any = true,
                    Err(e) => warn!("failed to watch {}: {e}", dir.display()),
                }
            }
            if !watched_any {
                return;
            }

            let target_name = std::ffi::OsStr::new("theme.toml");
            while let Ok(res) = rx.recv() {
                let Ok(ev) = res else { continue };
                if matches!(ev.kind, EventKind::Access(_)) {
                    continue;
                }
                let matches_theme = ev.paths.iter().any(|p| p.file_name() == Some(target_name));
                if !matches_theme {
                    continue;
                }
                let next_theme = ThemeConfig::load();
                debug!("reloaded theme: {next_theme:?}");
                handle.set_color_scheme(if next_theme.dark {
                    ColorScheme::Dark
                } else {
                    ColorScheme::Light
                });
                handle.update_if(move |st, _| {
                    if st.theme == next_theme {
                        return false;
                    }
                    st.theme = next_theme;
                    st.theme_ver = st.theme_ver.wrapping_add(1);
                    st.sync_bubble_overlays(false);
                    true
                });
            }
        })
        .ok();
}
