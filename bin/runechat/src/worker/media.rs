// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

use super::send::is_room_encrypted;

use std::sync::Arc;

use chat_ui::{UiAction, UiState};
use gomuks_client::GomuksClient;
use rune::AppHandle;
use tokio::sync::Semaphore;
use tracing::debug;

use crate::audio::{AudioEngine, VoiceRecorder};


pub(super) async fn handle_media_action(
    action: UiAction,
    client: GomuksClient,
    handle: AppHandle<UiState>,
    audio: AudioEngine,
    recorder: VoiceRecorder,
    media_sem: Arc<Semaphore>,
    gif_http: reqwest::Client,
) {
    match action {
        UiAction::RequestMedia {
            cache_key,
            mxc,
            encrypted,
            avatar_thumb,
            keys,
        } => {
            let Ok(_permit) = media_sem.acquire().await else {
                return;
            };
            match client
                .download_media_with_keys(&mxc, encrypted, avatar_thumb, keys.as_ref())
                .await
            {
                Ok(bytes) => {
                    let disk_path = client.cache_key_path(&mxc, encrypted, avatar_thumb);
                    handle.update(move |st, _| {
                        st.store_decoded_image_with_path(
                            cache_key,
                            bytes,
                            avatar_thumb,
                            Some(disk_path),
                        );
                    });
                }
                Err(e) => {
                    debug!("media fetch failed for {mxc}: {e}");
                    handle.update(move |st, _| {
                        st.mark_media_failed(&cache_key);
                    });
                }
            }
        }
        UiAction::SaveMediaToPath {
            mxc,
            encrypted,
            keys,
            dest,
        } => match client
            .download_media_with_keys(&mxc, encrypted, false, keys.as_ref())
            .await
        {
            Ok(bytes) => match tokio::fs::write(&dest, bytes).await {
                Ok(()) => {
                    let msg = format!("Saved to {}", dest.display());
                    handle.update(move |st, tx| st.set_toast_tx(msg, tx));
                }
                Err(e) => {
                    let msg = format!("Write failed: {e}");
                    handle.update(move |st, tx| st.set_toast_tx(msg, tx));
                }
            },
            Err(e) => {
                let msg = format!("Download failed: {e}");
                handle.update(move |st, tx| st.set_toast_tx(msg, tx));
            }
        },
        UiAction::SaveMediaBatchToDir { items, dir } => {
            if items.is_empty() {
                return;
            }
            if let Err(e) = tokio::fs::create_dir_all(&dir).await {
                let msg = format!("Could not create folder: {e}");
                handle.update(move |st, tx| st.set_toast_tx(msg, tx));
                return;
            }

            // Pre-allocate collision-safe destination paths in staging order so concurrent writes
            // never overwrite each other (e.g. multiple album photos named `image.jpg`).
            let mut used_names: std::collections::HashSet<String> =
                std::collections::HashSet::with_capacity(items.len());
            let mut jobs: Vec<(chat_ui::DownloadMediaItem, std::path::PathBuf)> =
                Vec::with_capacity(items.len());
            for (idx, item) in items.into_iter().enumerate() {
                let dest = unique_dest_path(&dir, &item.filename, idx, &mut used_names);
                jobs.push((item, dest));
            }

            const MAX_CONCURRENT_SAVES: usize = 4;
            let total = jobs.len();
            let sem = Arc::new(Semaphore::new(MAX_CONCURRENT_SAVES));
            let mut set = tokio::task::JoinSet::new();

            for (item, dest) in jobs {
                let sem_c = Arc::clone(&sem);
                let client_c = client.clone();
                set.spawn(async move {
                    let _permit = sem_c.acquire_owned().await.ok();
                    let bytes = client_c
                        .download_media_with_keys(&item.mxc, item.encrypted, false, item.keys.as_ref())
                        .await
                        .map_err(|e| e.to_string())?;
                    tokio::fs::write(&dest, bytes)
                        .await
                        .map_err(|e| e.to_string())?;
                    Ok::<(), String>(())
                });
            }

            let mut saved = 0usize;
            let mut failed = 0usize;
            while let Some(joined) = set.join_next().await {
                match joined {
                    Ok(Ok(())) => saved += 1,
                    _ => failed += 1,
                }
            }

            let folder_label = dir
                .file_name()
                .and_then(|n| n.to_str())
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .unwrap_or_else(|| dir.display().to_string());
            let msg = if saved == 0 {
                "Download failed — could not save items".to_owned()
            } else if failed > 0 {
                format!("Saved {saved} of {total} items to {folder_label} ({failed} failed)")
            } else if saved == 1 {
                format!("Saved 1 item to {folder_label}")
            } else {
                format!("Saved {saved} items to {folder_label}")
            };
            handle.update(move |st, tx| st.set_toast_tx(msg, tx));
        }
        UiAction::OpenMediaExternally {
            mxc,
            encrypted,
            keys,
            filename,
        } => match client
            .download_media_with_keys(&mxc, encrypted, false, keys.as_ref())
            .await
        {
            Ok(bytes) => {
                let safe_name: String = filename
                    .chars()
                    .map(|c| {
                        if c == '/' || c == '\\' || c == '\0' {
                            '_'
                        } else {
                            c
                        }
                    })
                    .collect();
                let out_path = gomuks_client::GomuksConfig::private_temp_dir()
                    .join(format!("open-{safe_name}"));
                if let Err(e) = tokio::fs::write(&out_path, bytes).await {
                    let msg = format!("Could not write temporary file: {e}");
                    handle.update(move |st, tx| st.set_toast_tx(msg, tx));
                    return;
                }
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let _ = tokio::fs::set_permissions(
                        &out_path,
                        std::fs::Permissions::from_mode(0o600),
                    )
                    .await;
                }
                if let Err(e) = spawn_external_open(out_path.as_os_str()) {
                    let msg = format!("Could not open file externally: {e}");
                    handle.update(move |st, tx| st.set_toast_tx(msg, tx));
                }
            }
            Err(e) => {
                let msg = format!("Could not open media: {e}");
                handle.update(move |st, tx| st.set_toast_tx(msg, tx));
            }
        },
        UiAction::ToggleAudio {
            event_id,
            mxc,
            encrypted,
            keys,
            mimetype,
            filename,
        } => {
            audio.toggle(
                event_id,
                mxc,
                encrypted,
                keys,
                mimetype,
                filename,
                client,
                handle,
            );
        }
        UiAction::SeekAudio { event_id, ratio } => {
            audio.seek(&event_id, ratio, &handle);
        }
        UiAction::CycleAudioSpeed => {
            audio.cycle_speed(&handle);
        }
        UiAction::StopAudio => {
            audio.stop(&handle);
        }
        UiAction::StartVoiceRecording => {
            recorder.start(handle).await;
        }
        UiAction::StopAndSendVoiceRecording { room_id } => {
            let is_enc = is_room_encrypted(&handle, &room_id).await;
            recorder.stop_and_send(room_id, is_enc, client, handle).await;
        }
        UiAction::CancelVoiceRecording => {
            recorder.cancel(handle).await;
        }
        UiAction::SearchGifs { query, seq } => {
            match crate::gif::fetch_tenor_gifs(&gif_http, &query).await {
                Ok(items) => {
                    handle.update(move |st, _| {
                        // Discard out-of-order responses from superseded searches!
                        if st.gif_picker.search_seq != seq {
                            return;
                        }
                        st.gif_picker.loading = false;
                        st.gif_picker.error = None;
                        st.gif_picker.results = items;
                        st.gif_picker.selected_idx = 0;
                        st.queue_gif_previews();
                    });
                }
                Err(err) => {
                    handle.update(move |st, _| {
                        if st.gif_picker.search_seq != seq {
                            return;
                        }
                        st.gif_picker.loading = false;
                        st.gif_picker.error = Some(err);
                    });
                }
            }
        }
        UiAction::StageAttachmentPaths { paths } => {
            for path in paths {
                match tokio::fs::read(&path).await {
                    Ok(bytes) if !bytes.is_empty() => {
                        let filename = path
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("attachment.bin")
                            .to_owned();
                        let mime = mime_guess::from_path(&path)
                            .first_or_octet_stream()
                            .essence_str()
                            .to_owned();
                        handle.update(move |st, _| {
                            st.push_staged_file(filename, mime, bytes, Some(path));
                        });
                    }
                    Ok(_) => {}
                    Err(e) => {
                        let msg = format!("Could not read {}: {e}", path.display());
                        handle.update(move |st, tx| st.set_toast_tx(msg, tx));
                    }
                }
            }
        }
        UiAction::SaveGifFavorites { items } => {
            let _ = tokio::task::spawn_blocking(move || {
                chat_ui::state::save_gif_favorites(&items);
            })
            .await;
        }
        UiAction::SaveDrafts { drafts } => {
            let _ = tokio::task::spawn_blocking(move || {
                chat_ui::state::save_drafts_sync(&drafts);
            })
            .await;
        }
        UiAction::SaveLayoutPrefs {
            sidebar_width,
            sidebar_sort,
            spaces_rail_collapsed,
        } => {
            let _ = tokio::task::spawn_blocking(move || {
                chat_ui::state::save_layout_prefs_sync(
                    sidebar_width,
                    sidebar_sort,
                    spaces_rail_collapsed,
                );
            })
            .await;
        }
        UiAction::SaveEmojiPrefs {
            skin_tone,
            frecency,
        } => {
            let _ = tokio::task::spawn_blocking(move || {
                chat_ui::state::save_emoji_prefs_sync(skin_tone, &frecency);
            })
            .await;
        }
        UiAction::LoadInlineVideo {
            event_id,
            mxc,
            encrypted,
            keys,
            filename,
            mimetype,
            dims,
            duration_ms,
            file_size,
            caption,
            expand,
        } => {
            match client
                .download_media_with_keys(&mxc, encrypted, false, keys.as_ref())
                .await
            {
                Ok(bytes) => {
                    let ext = infer_video_extension(&filename, mimetype.as_deref());
                    let base_path = client.cache_key_path(&mxc, encrypted, false);
                    let stem = base_path
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("clip");
                    let video_dir = base_path
                        .parent()
                        .map(|p| p.join("videos"))
                        .unwrap_or_else(|| std::env::temp_dir().join("runechat-videos"));
                    let video_path = video_dir.join(format!("{stem}.{ext}"));
                    let write_res = async {
                        tokio::fs::create_dir_all(&video_dir).await?;
                        if tokio::fs::metadata(&video_path).await.is_err() {
                            tokio::fs::write(&video_path, &bytes).await?;
                        }
                        Ok::<(), std::io::Error>(())
                    }
                    .await;
                    match write_res {
                        Ok(()) => {
                            handle.update(move |st, tx| {
                                st.attach_loaded_video(
                                    event_id,
                                    mxc,
                                    encrypted,
                                    keys,
                                    filename,
                                    caption,
                                    dims,
                                    duration_ms,
                                    file_size,
                                    video_path,
                                    expand,
                                    tx,
                                );
                            });
                        }
                        Err(e) => {
                            let err = format!("Cache write failed: {e}");
                            handle.update(move |st, _| st.mark_video_failed(&event_id, err));
                        }
                    }
                }
                Err(e) => {
                    let err = format!("Download failed: {e}");
                    handle.update(move |st, _| st.mark_video_failed(&event_id, err));
                }
            }
        }
        UiAction::FetchGifPreview { gif_id, url } => {
            let Ok(_permit) = media_sem.acquire().await else {
                return;
            };
            match crate::gif::fetch_gif_bytes(&gif_http, &url, &format!("prev-{gif_id}")).await {
                Ok(bytes) => {
                    handle.update(move |st, _| {
                        st.store_gif_preview(gif_id, bytes);
                    });
                }
                Err(e) => {
                    debug!("GIF preview fetch failed for {gif_id}: {e}");
                    handle.update(move |st, _| {
                        st.pending_gif_previews.remove(&gif_id);
                    });
                }
            }
        }
        UiAction::SendGif {
            room_id,
            gif,
            reply_to,
            thread_root,
        } => {
            let is_enc = is_room_encrypted(&handle, &room_id).await;
            crate::gif::send_gif_flow(
                &gif_http,
                &client,
                &handle,
                room_id,
                gif,
                reply_to,
                thread_root,
                is_enc,
            )
            .await;
        }
        UiAction::OpenExternalUrl(url)
            if url.starts_with("https://")
                || url.starts_with("http://")
                || url.starts_with("mailto:") =>
        {
            if let Err(e) = spawn_external_open(std::ffi::OsStr::new(&url)) {
                let msg = format!("Could not open link: {e}");
                handle.update(move |st, tx| st.set_toast_tx(msg, tx));
            }
        }
        _ => {}
    }
}

fn spawn_external_open(target: &std::ffi::OsStr) -> std::io::Result<()> {
    #[cfg(target_os = "macos")]
    let mut cmd = {
        let mut c = tokio::process::Command::new("open");
        c.arg(target);
        c
    };
    #[cfg(target_os = "windows")]
    let mut cmd = {
        let mut c = tokio::process::Command::new("cmd");
        c.args(["/C", "start", ""]).arg(target);
        c
    };
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let mut cmd = {
        let mut c = tokio::process::Command::new("xdg-open");
        c.arg(target);
        c
    };
    cmd.stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map(|_| ())
}

fn infer_video_extension(filename: &str, mimetype: Option<&str>) -> &'static str {
    if let Some(ext) = std::path::Path::new(filename)
        .extension()
        .and_then(|e| e.to_str())
    {
        match ext.to_ascii_lowercase().as_str() {
            "mp4" | "m4v" => return "mp4",
            "webm" => return "webm",
            "mov" => return "mov",
            "mkv" => return "mkv",
            "ogv" => return "ogv",
            "avi" => return "avi",
            "3gp" => return "3gp",
            _ => {}
        }
    }
    match mimetype.unwrap_or("") {
        "video/webm" => "webm",
        "video/quicktime" => "mov",
        "video/x-matroska" => "mkv",
        "video/ogg" => "ogv",
        "video/3gpp" => "3gp",
        _ => "mp4",
    }
}

/// Sanitizes an untrusted attachment filename and appends `-2`, `-3`, … when a collision
/// already exists in `used_names` or on disk inside `dir`.
fn unique_dest_path(
    dir: &std::path::Path,
    raw_name: &str,
    idx: usize,
    used_names: &mut std::collections::HashSet<String>,
) -> std::path::PathBuf {
    let base = std::path::Path::new(raw_name)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("");
    let cleaned: String = base
        .chars()
        .map(|c| {
            if c == '/' || c == '\\' || c == '\0' || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    let cleaned = cleaned.trim().trim_start_matches('.');
    let safe = if cleaned.is_empty() || cleaned == "." || cleaned == ".." {
        format!("attachment-{}.bin", idx + 1)
    } else {
        cleaned.to_owned()
    };

    let (stem, ext) = match safe.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() && !e.is_empty() => (s.to_owned(), Some(e.to_owned())),
        _ => (safe.clone(), None),
    };

    let mut suffix = 1usize;
    loop {
        let candidate = if suffix == 1 {
            safe.clone()
        } else if let Some(ref e) = ext {
            format!("{stem}-{suffix}.{e}")
        } else {
            format!("{stem}-{suffix}")
        };
        let key = candidate.to_ascii_lowercase();
        let path = dir.join(&candidate);
        if !used_names.contains(&key) && !path.exists() {
            used_names.insert(key);
            return path;
        }
        suffix += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::unique_dest_path;
    use std::collections::HashSet;

    #[test]
    fn unique_dest_path_sanitizes_and_deduplicates_collisions() {
        let dir = std::env::temp_dir().join(format!(
            "runechat-dl-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let mut used = HashSet::new();
        let p1 = unique_dest_path(&dir, "../../image.jpg", 0, &mut used);
        let p2 = unique_dest_path(&dir, "image.jpg", 1, &mut used);
        let p3 = unique_dest_path(&dir, "IMAGE.JPG", 2, &mut used);
        let p4 = unique_dest_path(&dir, "..", 3, &mut used);

        assert_eq!(p1.file_name().unwrap(), "image.jpg");
        assert_eq!(p2.file_name().unwrap(), "image-2.jpg");
        assert_eq!(p3.file_name().unwrap(), "IMAGE-3.JPG");
        assert_eq!(p4.file_name().unwrap(), "attachment-4.bin");

        let _ = std::fs::remove_dir_all(&dir);
    }
}

