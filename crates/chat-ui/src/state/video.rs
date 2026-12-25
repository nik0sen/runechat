// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

use std::path::PathBuf;
use std::time::Duration;

use gomuks_client::EncryptedFileKeys;
use rune::{Live, LiveText, Player, PlayerState, Tx};

use super::{
    InlineVideoPlayer, UiAction, UiState, VIDEO_TICK_WAKE, VideoLightboxState, format_video_secs,
};

impl UiState {
    /// Requests downloading/decrypting a video clip for native inline playback (and optionally expands it).
    #[allow(clippy::too_many_arguments)]
    pub fn request_inline_video(
        &mut self,
        event_id: String,
        mxc: String,
        encrypted: bool,
        keys: Option<EncryptedFileKeys>,
        filename: String,
        mimetype: Option<String>,
        dims: Option<(u32, u32)>,
        duration_ms: Option<u64>,
        file_size: Option<u64>,
        caption: Option<String>,
        expand: bool,
        tx: &mut Tx,
    ) {
        if expand {
            self.video_lightbox = Some(VideoLightboxState {
                event_id: event_id.clone(),
                mxc: mxc.clone(),
                encrypted,
                keys: keys.clone(),
                filename: filename.clone(),
                caption: caption.clone(),
                dims,
                duration_ms,
                file_size,
            });
            self.video_ver = self.video_ver.wrapping_add(1);
        }

        // If already loaded, immediately play/resume it!
        if self.video_players.contains_key(&event_id) {
            self.play_loaded_video(&event_id, tx);
            return;
        }
        if self.loading_videos.contains(&event_id) {
            return;
        }
        self.failed_videos.remove(&event_id);
        self.loading_videos.insert(event_id.clone());
        self.video_ver = self.video_ver.wrapping_add(1);
        self.emit(UiAction::LoadInlineVideo {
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
        });
    }

    /// Called by the background worker once the decrypted video file is ready on disk.
    #[allow(clippy::too_many_arguments)]
    pub fn attach_loaded_video(
        &mut self,
        event_id: String,
        mxc: String,
        encrypted: bool,
        keys: Option<EncryptedFileKeys>,
        filename: String,
        caption: Option<String>,
        dims: Option<(u32, u32)>,
        duration_ms: Option<u64>,
        file_size: Option<u64>,
        disk_path: PathBuf,
        expand: bool,
        tx: &mut Tx,
    ) {
        self.loading_videos.remove(&event_id);
        self.failed_videos.remove(&event_id);

        // Stop any active voice note & pause other playing inline videos so audio never overlaps.
        if self.audio.playing {
            self.emit(UiAction::StopAudio);
        }
        self.pause_all_videos(Some(&event_id));

        let player = Player::file(&disk_path);
        if let Some(waker) = &self.waker {
            player.set_waker(waker.clone());
        }
        player.set_muted(false);
        player.play();

        let total_s = duration_ms.map(|ms| ms as f64 / 1000.0).unwrap_or(0.0);
        let init_time = format!("0:00 / {}", format_video_secs(total_s));
        let vp = InlineVideoPlayer {
            event_id: event_id.clone(),
            mxc: mxc.clone(),
            encrypted,
            keys: keys.clone(),
            filename: filename.clone(),
            caption: caption.clone(),
            dims,
            duration_ms,
            file_size,
            disk_path,
            last_state: player.state(),
            last_muted: false,
            last_rate: 1.0,
            last_looping: false,
            player,
            progress_live: Live::new(0.0),
            time_live: LiveText::new(init_time),
        };
        self.video_players.insert(event_id.clone(), vp);
        self.video_player_lru.retain(|id| id != &event_id);
        self.video_player_lru.push_back(event_id.clone());
        self.enforce_video_cache_cap();

        if expand {
            self.video_lightbox = Some(VideoLightboxState {
                event_id,
                mxc,
                encrypted,
                keys,
                filename,
                caption,
                dims,
                duration_ms,
                file_size,
            });
        }

        self.video_ver = self.video_ver.wrapping_add(1);
        tx.wake_after_key(VIDEO_TICK_WAKE, Duration::from_millis(80));
    }

    pub fn mark_video_failed(&mut self, event_id: &str, err: String) {
        self.loading_videos.remove(event_id);
        self.failed_videos.insert(event_id.to_owned(), err);
        self.video_ver = self.video_ver.wrapping_add(1);
    }

    pub fn play_loaded_video(&mut self, event_id: &str, tx: &mut Tx) {
        if self.audio.playing {
            self.emit(UiAction::StopAudio);
        }
        self.pause_all_videos(Some(event_id));
        if let Some(vp) = self.video_players.get_mut(event_id) {
            if vp.player.state() == PlayerState::Ended {
                vp.player.seek(0.0);
            }
            vp.player.play();
            vp.last_state = vp.player.state();
            self.video_player_lru.retain(|id| id != event_id);
            self.video_player_lru.push_back(event_id.to_owned());
            self.video_ver = self.video_ver.wrapping_add(1);
            tx.wake_after_key(VIDEO_TICK_WAKE, Duration::from_millis(80));
        }
    }

    pub fn toggle_inline_video(&mut self, event_id: &str, tx: &mut Tx) {
        let is_playing = self
            .video_players
            .get(event_id)
            .is_some_and(|vp| vp.player.is_playing());
        if is_playing {
            if let Some(vp) = self.video_players.get_mut(event_id) {
                vp.player.pause();
                vp.last_state = vp.player.state();
                self.video_ver = self.video_ver.wrapping_add(1);
            }
        } else {
            self.play_loaded_video(event_id, tx);
        }
    }

    pub fn expand_loaded_video(&mut self, event_id: &str) {
        if let Some(vp) = self.video_players.get(event_id) {
            self.video_lightbox = Some(VideoLightboxState {
                event_id: vp.event_id.clone(),
                mxc: vp.mxc.clone(),
                encrypted: vp.encrypted,
                keys: vp.keys.clone(),
                filename: vp.filename.clone(),
                caption: vp.caption.clone(),
                dims: vp.dims,
                duration_ms: vp.duration_ms,
                file_size: vp.file_size,
            });
            self.video_ver = self.video_ver.wrapping_add(1);
        }
    }

    pub fn close_video_lightbox(&mut self, tx: &mut Tx) {
        if self.video_lightbox.take().is_some() {
            self.video_ver = self.video_ver.wrapping_add(1);
            tx.focus("composer-input", false);
        }
    }

    pub fn pause_all_videos(&mut self, except_event_id: Option<&str>) {
        let mut any = false;
        for (id, vp) in &mut self.video_players {
            if except_event_id == Some(id.as_str()) {
                continue;
            }
            if vp.player.is_playing() {
                vp.player.pause();
                vp.last_state = vp.player.state();
                any = true;
            }
        }
        if any {
            self.video_ver = self.video_ver.wrapping_add(1);
        }
    }

    pub fn seek_video(&mut self, event_id: &str, frac: f32, exact: bool, tx: &mut Tx) {
        if let Some(vp) = self.video_players.get_mut(event_id) {
            let dur = vp
                .player
                .duration()
                .or_else(|| vp.duration_ms.map(|ms| ms as f64 / 1000.0))
                .unwrap_or(0.0);
            if dur > 0.0 {
                let clamped = frac.clamp(0.0, 1.0);
                let target = dur * clamped as f64;
                if exact {
                    vp.player.seek(target);
                } else {
                    vp.player.seek_fast(target);
                }
                vp.progress_live.set(clamped);
                vp.time_live.set(format!(
                    "{} / {}",
                    format_video_secs(target),
                    format_video_secs(dur)
                ));
                if vp.player.is_playing() {
                    tx.wake_after_key(VIDEO_TICK_WAKE, Duration::from_millis(80));
                }
            }
        }
    }

    pub fn step_video_seconds(&mut self, event_id: &str, delta_secs: f64, tx: &mut Tx) {
        if let Some(vp) = self.video_players.get_mut(event_id) {
            let dur = vp
                .player
                .duration()
                .or_else(|| vp.duration_ms.map(|ms| ms as f64 / 1000.0))
                .unwrap_or(0.0);
            if dur > 0.0 {
                let target = (vp.player.time() + delta_secs).clamp(0.0, dur);
                vp.player.seek(target);
                vp.progress_live.set((target / dur).clamp(0.0, 1.0) as f32);
                vp.time_live.set(format!(
                    "{} / {}",
                    format_video_secs(target),
                    format_video_secs(dur)
                ));
                if vp.player.is_playing() {
                    tx.wake_after_key(VIDEO_TICK_WAKE, Duration::from_millis(80));
                }
            }
        }
    }

    pub fn toggle_video_mute(&mut self, event_id: &str) {
        if let Some(vp) = self.video_players.get_mut(event_id) {
            let next = !vp.player.muted();
            vp.player.set_muted(next);
            vp.last_muted = next;
            self.video_ver = self.video_ver.wrapping_add(1);
        }
    }

    pub fn cycle_video_speed(&mut self, event_id: &str) {
        if let Some(vp) = self.video_players.get_mut(event_id) {
            let cur = vp.player.rate();
            let next = if cur < 1.2 {
                1.5
            } else if cur < 1.8 {
                2.0
            } else {
                1.0
            };
            vp.player.set_rate(next);
            vp.last_rate = next;
            self.video_ver = self.video_ver.wrapping_add(1);
        }
    }

    pub fn toggle_video_loop(&mut self, event_id: &str) {
        if let Some(vp) = self.video_players.get_mut(event_id) {
            let next = !vp.player.looping();
            vp.player.set_looping(next);
            vp.last_looping = next;
            self.video_ver = self.video_ver.wrapping_add(1);
        }
    }

    /// Zero-rebuild 12.5 Hz progress & time ticker for active inline/expanded video players.
    /// Only returns `true` (requesting a UI rebuild) when a player's discrete state changes.
    pub(super) fn poll_video_players(&mut self, tx: &mut Tx) -> bool {
        let mut any_active = false;
        let mut state_changed = false;
        for vp in self.video_players.values_mut() {
            let st = vp.player.state();
            let mut this_changed = false;
            if st != vp.last_state {
                vp.last_state = st.clone();
                state_changed = true;
                this_changed = true;
            }
            if let Some((nw, nh)) = vp.player.natural_size()
                && nw > 0
                && nh > 0
                && vp.dims != Some((nw, nh))
            {
                vp.dims = Some((nw, nh));
                state_changed = true;
                this_changed = true;
            }
            let is_live = vp.player.is_playing() || st == PlayerState::Loading;
            if is_live {
                any_active = true;
            }
            if is_live || this_changed {
                let dur = vp
                    .player
                    .duration()
                    .or_else(|| vp.duration_ms.map(|ms| ms as f64 / 1000.0))
                    .unwrap_or(0.0);
                let pos = vp.player.time().max(0.0);
                if dur > 0.0 {
                    let frac = (pos / dur).clamp(0.0, 1.0) as f32;
                    vp.progress_live.set(frac);
                    vp.time_live.set(format!(
                        "{} / {}",
                        format_video_secs(pos),
                        format_video_secs(dur)
                    ));
                } else if pos > 0.0 {
                    vp.time_live.set(format_video_secs(pos));
                }
            }
        }
        if state_changed {
            self.video_ver = self.video_ver.wrapping_add(1);
        }
        if any_active {
            tx.wake_after_key(VIDEO_TICK_WAKE, Duration::from_millis(80));
        }
        state_changed
    }

    fn enforce_video_cache_cap(&mut self) {
        const MAX_VIDEO_PLAYERS: usize = 6;
        let lb_id = self.video_lightbox.as_ref().map(|v| v.event_id.clone());
        let mut scanned = 0usize;
        let max_scan = self.video_player_lru.len();
        while self.video_players.len() > MAX_VIDEO_PLAYERS && scanned < max_scan {
            scanned += 1;
            let Some(oldest) = self.video_player_lru.pop_front() else {
                break;
            };
            let keep = lb_id.as_deref() == Some(oldest.as_str())
                || self
                    .video_players
                    .get(&oldest)
                    .is_some_and(|vp| vp.player.is_playing());
            if keep {
                self.video_player_lru.push_back(oldest);
                continue;
            }
            self.video_players.remove(&oldest);
        }
    }
}
