// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use chat_ui::UiState;
use chat_ui::shaders::WAVEFORM_BARS;
use gomuks_client::{EncryptedFileKeys, GomuksClient, SendMessageParams};
use rune::{AppHandle, AudioClip, AudioClipPlayer, AudioTrim};
use tokio::process::Child;
use tracing::warn;

const RMS_BUCKET_MS: u64 = 25;

struct ActiveTrack {
    event_id: String,
    player: AudioClipPlayer,
    duration_ms: u64,
    sample_rate: u32,
    rms_envelope: Arc<Vec<f32>>,
}

#[derive(Clone, Default)]
pub struct AudioEngine {
    inner: Arc<Mutex<Option<ActiveTrack>>>,
    speed: Arc<Mutex<f32>>,
    ticker_gen: Arc<AtomicU64>,
    play_gen: Arc<AtomicU64>,
}

impl AudioEngine {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(None)),
            speed: Arc::new(Mutex::new(1.0)),
            ticker_gen: Arc::new(AtomicU64::new(0)),
            play_gen: Arc::new(AtomicU64::new(0)),
        }
    }

    pub fn current_speed(&self) -> f32 {
        *self.speed.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn cycle_speed(&self, handle: &AppHandle<UiState>) {
        let next = {
            let mut s = self.speed.lock().unwrap_or_else(|e| e.into_inner());
            *s = if (*s - 1.0).abs() < 0.05 {
                1.5
            } else if (*s - 1.5).abs() < 0.05 {
                2.0
            } else {
                1.0
            };
            *s
        };
        {
            let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(active) = guard.as_ref() {
                active.player.set_rate(next);
            }
        }
        handle.update(move |st, _| {
            st.audio.speed = next;
        });
    }

    #[allow(clippy::too_many_arguments)]
    pub fn toggle(
        &self,
        event_id: String,
        mxc: String,
        encrypted: bool,
        keys: Option<EncryptedFileKeys>,
        mimetype: Option<String>,
        filename: Option<String>,
        client: GomuksClient,
        handle: AppHandle<UiState>,
    ) {
        // Fast path: toggle play/pause if this exact event is already loaded
        {
            let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(active) = guard.as_ref()
                && active.event_id == event_id
            {
                self.play_gen.fetch_add(1, Ordering::AcqRel);
                if active.player.is_playing() {
                    active.player.pause();
                    let pos_ms = frame_to_ms(active.player.frame_position(), active.sample_rate);
                    handle.update(move |st, _| {
                        st.audio.playing = false;
                        st.audio.position_ms = pos_ms;
                        st.audio_level_live.set(0.0);
                        if st.bubbles.card_visible {
                            st.sync_bubble_overlays(false);
                        }
                    });
                } else {
                    active.player.set_rate(self.current_speed());
                    active.player.play();
                    handle.update(move |st, _| {
                        st.pause_all_videos(None);
                        st.audio.playing = true;
                        st.audio.error = None;
                        if st.bubbles.card_visible {
                            st.sync_bubble_overlays(false);
                        }
                    });
                    self.spawn_ticker(event_id, handle);
                }
                return;
            }
        }

        // Stop any previous track & invalidate in-flight async loads before loading the new one
        self.stop_internal();
        let my_gen = self.play_gen.fetch_add(1, Ordering::AcqRel) + 1;

        let eid_loading = event_id.clone();
        let spd = self.current_speed();
        handle.update(move |st, _| {
            st.pause_all_videos(None);
            st.audio.active_event_id = Some(eid_loading);
            st.audio.loading = true;
            st.audio.playing = false;
            st.audio.position_ms = 0;
            st.audio.duration_ms = 0;
            st.audio.speed = spd;
            st.audio.error = None;
        });

        let engine = self.clone();
        tokio::spawn(async move {
            let bytes = match client
                .download_media_with_keys(&mxc, encrypted, false, keys.as_ref())
                .await
            {
                Ok(b) => b,
                Err(e) => {
                    warn!("audio download failed: {e}");
                    let msg = e.to_string();
                    handle.update(move |st, _| {
                        if st.audio.active_event_id.as_deref() == Some(event_id.as_str()) {
                            st.audio.loading = false;
                            st.audio.error = Some(msg);
                        }
                    });
                    return;
                }
            };
            if engine.play_gen.load(Ordering::Acquire) != my_gen {
                return;
            }

            let hint = guess_audio_ext(mimetype.as_deref(), filename.as_deref());
            let decoded = tokio::task::spawn_blocking(move || {
                let clip = AudioClip::decode_with_hint(bytes, hint.as_deref(), AudioTrim::Auto)?;
                let (bars, rms_env) = analyze_clip_waveform(&clip);
                Ok::<_, rune::AudioClipError>((clip, bars, rms_env))
            })
            .await;

            if engine.play_gen.load(Ordering::Acquire) != my_gen {
                return;
            }

            let (clip, waveform_bars, rms_envelope) = match decoded {
                Ok(Ok(res)) => res,
                Ok(Err(e)) => {
                    warn!("audio decode failed: {e}");
                    let msg = format!("Decode error: {e}");
                    handle.update(move |st, _| {
                        if st.audio.active_event_id.as_deref() == Some(event_id.as_str()) {
                            st.audio.loading = false;
                            st.audio.error = Some(msg);
                        }
                    });
                    return;
                }
                Err(e) => {
                    warn!("audio decode task failed: {e}");
                    handle.update(move |st, _| {
                        if st.audio.active_event_id.as_deref() == Some(event_id.as_str()) {
                            st.audio.loading = false;
                        }
                    });
                    return;
                }
            };

            let duration_ms = clip.duration().as_millis() as u64;
            let sample_rate = clip.sample_rate().max(1);
            let player = match AudioClipPlayer::open(clip) {
                Ok(p) => p,
                Err(e) => {
                    warn!("audio output open failed: {e}");
                    let msg = format!("Audio output error: {e}");
                    handle.update(move |st, _| {
                        if st.audio.active_event_id.as_deref() == Some(event_id.as_str()) {
                            st.audio.loading = false;
                            st.audio.error = Some(msg);
                        }
                    });
                    return;
                }
            };

            let rate = engine.current_speed();
            {
                let mut guard = engine.inner.lock().unwrap_or_else(|e| e.into_inner());
                if engine.play_gen.load(Ordering::Acquire) != my_gen {
                    player.stop();
                    return;
                }
                if let Some(prev) = guard.take() {
                    prev.player.stop();
                }
                player.set_rate(rate);
                player.play();
                *guard = Some(ActiveTrack {
                    event_id: event_id.clone(),
                    player,
                    duration_ms,
                    sample_rate,
                    rms_envelope: Arc::new(rms_envelope),
                });
            }

            let eid_ready = event_id.clone();
            handle.update(move |st, _| {
                if st.audio_waveforms.len() > 128 {
                    st.audio_waveforms.clear();
                }
                st.audio_waveforms
                    .insert(eid_ready.clone(), waveform_bars);
                st.audio.active_event_id = Some(eid_ready);
                st.audio.loading = false;
                st.audio.playing = true;
                st.audio.position_ms = 0;
                st.audio.duration_ms = duration_ms;
                st.audio.speed = rate;
                st.audio.error = None;
                st.audio_progress_live.set(0.0);
                st.audio_level_live.set(0.0);
                st.audio_time_live
                    .set(format!("0:00 / {}", chat_state::format_duration_ms(duration_ms)));
                if st.bubbles.card_visible {
                    st.sync_bubble_overlays(false);
                }
            });
            engine.spawn_ticker(event_id, handle);
        });
    }

    pub fn seek(&self, event_id: &str, ratio: f32, handle: &AppHandle<UiState>) {
        let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let Some(active) = guard.as_ref() else {
            return;
        };
        if active.event_id != event_id || active.duration_ms == 0 {
            return;
        }
        let dur_ms = active.duration_ms;
        let clamped = ratio.clamp(0.0, 1.0);
        let target_ms = ((dur_ms as f32) * clamped) as u64;
        active.player.seek(Duration::from_millis(target_ms));
        handle.update(move |st, _| {
            st.audio.position_ms = target_ms;
            st.audio_progress_live.set(clamped);
            st.audio_time_live.set(format!(
                "{} / {}",
                chat_state::format_duration_ms(target_ms),
                chat_state::format_duration_ms(dur_ms)
            ));
        });
    }

    pub fn stop(&self, handle: &AppHandle<UiState>) {
        self.stop_internal();
        handle.update(|st, _| {
            st.audio.playing = false;
            st.audio.loading = false;
            st.audio.position_ms = 0;
            st.audio_level_live.set(0.0);
            if st.bubbles.card_visible {
                st.sync_bubble_overlays(false);
            }
        });
    }

    fn stop_internal(&self) {
        self.play_gen.fetch_add(1, Ordering::AcqRel);
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(prev) = guard.take() {
            prev.player.stop();
        }
    }

    fn spawn_ticker(&self, event_id: String, handle: AppHandle<UiState>) {
        let ticker_id = self.ticker_gen.fetch_add(1, Ordering::Relaxed) + 1;
        let gen_arc = Arc::clone(&self.ticker_gen);
        let inner = Arc::clone(&self.inner);
        tokio::spawn(async move {
            let mut ticker = tokio::time::interval(Duration::from_millis(33));
            let mut smoothed_level = 0.0f32;
            let mut last_sec_shown: u64 = u64::MAX;
            loop {
                ticker.tick().await;
                if gen_arc.load(Ordering::Relaxed) != ticker_id {
                    break;
                }
                let snapshot = {
                    let guard = inner.lock().unwrap_or_else(|e| e.into_inner());
                    match guard.as_ref() {
                        Some(active) if active.event_id == event_id => {
                            let playing = active.player.is_playing();
                            let pos_ms =
                                frame_to_ms(active.player.frame_position(), active.sample_rate);
                            let raw_level = if playing && !active.rms_envelope.is_empty() {
                                let idx = (pos_ms / RMS_BUCKET_MS) as usize;
                                active
                                    .rms_envelope
                                    .get(idx.min(active.rms_envelope.len() - 1))
                                    .copied()
                                    .unwrap_or(0.0)
                            } else {
                                0.0
                            };
                            Some((playing, pos_ms, active.duration_ms, raw_level))
                        }
                        _ => None,
                    }
                };
                let Some((playing, pos_ms, dur_ms, raw_level)) = snapshot else {
                    break;
                };
                // Analog VU-style attack/release smoothing for organic shader bloom
                let alpha = if raw_level > smoothed_level { 0.42 } else { 0.18 };
                smoothed_level = if playing {
                    smoothed_level + (raw_level - smoothed_level) * alpha
                } else {
                    0.0
                };
                let level_now = smoothed_level.clamp(0.0, 1.0);
                let next_pos = if playing {
                    pos_ms
                } else if pos_ms >= dur_ms.saturating_sub(150) {
                    0
                } else {
                    pos_ms
                };
                let cur_sec = next_pos / 1000;
                let update_clock = cur_sec != last_sec_shown || !playing;
                last_sec_shown = cur_sec;

                let eid_cb = event_id.clone();
                handle.update_if(move |st, _| {
                    if st.audio.active_event_id.as_deref() != Some(eid_cb.as_str()) {
                        return false;
                    }
                    let frac = if dur_ms > 0 {
                        (next_pos as f32 / dur_ms as f32).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    // Drive live GPU shader uniforms & clock at 30Hz with ZERO view() rebuilds!
                    st.audio_progress_live.set(frac);
                    st.audio_level_live.set(level_now);
                    if update_clock {
                        st.audio_time_live.set(format!(
                            "{} / {}",
                            chat_state::format_duration_ms(next_pos),
                            chat_state::format_duration_ms(dur_ms)
                        ));
                    }
                    let needs_view = st.audio.playing != playing;
                    st.audio.playing = playing;
                    st.audio.position_ms = next_pos;
                    if needs_view && st.bubbles.card_visible {
                        st.sync_bubble_overlays(false);
                    }
                    needs_view
                });
                if !playing {
                    break;
                }
            }
        });
    }
}

// ---------------------------------------------------------------------------
// PipeWire Voice Note Recorder (`pw-record` -> `ffmpeg` Ogg/Opus -> gomuks)
// ---------------------------------------------------------------------------

struct ActiveRecording {
    child: Child,
    wav_path: PathBuf,
    started_at: Instant,
}

#[derive(Clone, Default)]
pub struct VoiceRecorder {
    inner: Arc<tokio::sync::Mutex<Option<ActiveRecording>>>,
    seq: Arc<AtomicU64>,
}

impl VoiceRecorder {
    pub fn new() -> Self {
        Self::default()
    }

    pub async fn start(&self, handle: AppHandle<UiState>) {
        let mut guard = self.inner.lock().await;
        if guard.is_some() {
            return;
        }
        let n = self.seq.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let wav_path =
            gomuks_client::GomuksConfig::private_temp_dir().join(format!("voice-{pid}-{n}.wav"));
        let _ = tokio::fs::remove_file(&wav_path).await;

        let child = match tokio::process::Command::new("pw-record")
            .args(["--format=s16", "--rate=48000", "--channels=1"])
            .arg(&wav_path)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
        {
            Ok(c) => c,
            Err(e) => {
                let msg = if e.kind() == std::io::ErrorKind::NotFound {
                    "Voice recording requires PipeWire (pw-record not found)".to_owned()
                } else {
                    format!("Could not start mic recording (pw-record): {e}")
                };
                handle.update(move |st, tx| {
                    st.voice_rec.active = false;
                    st.voice_rec.error = Some(msg.clone());
                    st.set_toast_tx(msg, tx);
                });
                return;
            }
        };

        *guard = Some(ActiveRecording {
            child,
            wav_path,
            started_at: Instant::now(),
        });
        drop(guard);

        handle.update(|st, _| {
            st.voice_rec.active = true;
            st.voice_rec.encoding = false;
            st.voice_rec.elapsed_ms = 0;
            st.voice_rec.error = None;
            st.voice_rec_time_live.set("0:00");
        });

        let inner = Arc::clone(&self.inner);
        tokio::spawn(async move {
            let mut ticker = tokio::time::interval(Duration::from_millis(250));
            loop {
                ticker.tick().await;
                let elapsed = {
                    let g = inner.lock().await;
                    g.as_ref().map(|r| r.started_at.elapsed().as_millis() as u64)
                };
                let Some(ms) = elapsed else {
                    break;
                };
                handle.update_if(move |st, _| {
                    if !st.voice_rec.active {
                        return false;
                    }
                    st.voice_rec.elapsed_ms = ms;
                    // LiveText updates the recording clock with ZERO view() rebuilds!
                    st.voice_rec_time_live
                        .set(chat_state::format_duration_ms(ms));
                    false
                });
            }
        });
    }

    pub async fn cancel(&self, handle: AppHandle<UiState>) {
        let rec = self.inner.lock().await.take();
        if let Some(mut r) = rec {
            let _ = r.child.kill().await;
            let _ = tokio::fs::remove_file(&r.wav_path).await;
        }
        handle.update(|st, _| {
            st.voice_rec.active = false;
            st.voice_rec.encoding = false;
            st.voice_rec.elapsed_ms = 0;
            st.voice_rec.error = None;
        });
    }

    pub async fn stop_and_send(
        &self,
        room_id: String,
        is_encrypted: bool,
        client: GomuksClient,
        handle: AppHandle<UiState>,
    ) {
        let rec = self.inner.lock().await.take();
        let Some(mut r) = rec else {
            return;
        };

        handle.update(|st, _| {
            st.voice_rec.active = false;
            st.voice_rec.encoding = true;
        });

        // Gracefully signal SIGINT so pw-record flushes the WAV header
        if let Some(pid) = r.child.id() {
            let _ = tokio::process::Command::new("kill")
                .args(["-INT", &pid.to_string()])
                .status()
                .await;
        }
        let _ = tokio::time::timeout(Duration::from_secs(2), r.child.wait()).await;
        let _ = r.child.kill().await;

        let ogg_path = r.wav_path.with_extension("ogg");
        let conv = tokio::process::Command::new("ffmpeg")
            .args([
                "-y",
                "-i",
            ])
            .arg(&r.wav_path)
            .args([
                "-c:a",
                "libopus",
                "-b:a",
                "32k",
                "-vbr",
                "on",
                "-application",
                "voip",
            ])
            .arg(&ogg_path)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .await;

        let _ = tokio::fs::remove_file(&r.wav_path).await;

        match conv {
            Ok(s) if s.success() => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let _ = tokio::fs::remove_file(&ogg_path).await;
                handle.update(|st, tx| {
                    st.voice_rec.encoding = false;
                    st.set_toast_tx("Voice encoding requires ffmpeg (not found in PATH)", tx);
                });
                return;
            }
            _ => {
                let _ = tokio::fs::remove_file(&ogg_path).await;
                handle.update(|st, tx| {
                    st.voice_rec.encoding = false;
                    st.set_toast_tx("Failed to encode voice note (ffmpeg)", tx);
                });
                return;
            }
        }

        let bytes = match tokio::fs::read(&ogg_path).await {
            Ok(b) if !b.is_empty() => b,
            _ => {
                let _ = tokio::fs::remove_file(&ogg_path).await;
                handle.update(|st, tx| {
                    st.voice_rec.encoding = false;
                    st.set_toast_tx("Recorded voice note was empty", tx);
                });
                return;
            }
        };
        let _ = tokio::fs::remove_file(&ogg_path).await;

        match client
            .upload_media(bytes, "voice-message.ogg", "audio/ogg", is_encrypted, true)
            .await
        {
            Ok(base_content) => {
                let params = SendMessageParams {
                    room_id,
                    base_content: Some(base_content),
                    text: String::new(),
                    relates_to: None,
                    mentions: None,
                    url_previews: Vec::new(),
                    extra: None,
                };
                match client.send_message(params).await {
                    Ok(ev) => {
                        handle.update(move |st, tx| {
                            st.voice_rec.encoding = false;
                            st.chat.apply_local_echo(ev);
                            tx.scroll_to_bottom("chat-scroll");
                        });
                    }
                    Err(e) => {
                        let msg = format!("Voice send failed: {e}");
                        handle.update(move |st, tx| {
                            st.voice_rec.encoding = false;
                            st.set_toast_tx(msg, tx);
                        });
                    }
                }
            }
            Err(e) => {
                let msg = format!("Voice upload failed: {e}");
                handle.update(move |st, tx| {
                    st.voice_rec.encoding = false;
                    st.set_toast_tx(msg, tx);
                });
            }
        }
    }
}

fn frame_to_ms(frames: u64, sample_rate: u32) -> u64 {
    if sample_rate == 0 {
        return 0;
    }
    frames.saturating_mul(1000) / u64::from(sample_rate)
}

/// Computes both a 40-bar perceptual waveform and a 40Hz RMS loudness envelope from decoded PCM.
fn analyze_clip_waveform(clip: &AudioClip) -> ([f32; WAVEFORM_BARS], Vec<f32>) {
    let samples = clip.samples();
    let ch = usize::from(clip.channels().max(1));
    let total_frames = samples.len() / ch;
    let mut bars = [0.16f32; WAVEFORM_BARS];
    if total_frames == 0 {
        return (bars, Vec::new());
    }

    // 1. 40 perceptual bars (RMS + soft peak blend so syllables pop crisply)
    let mut raw_bars = [0.0f32; WAVEFORM_BARS];
    let mut max_bar = 0.0f32;
    for (i, slot) in raw_bars.iter_mut().enumerate() {
        let start_f = (i * total_frames) / WAVEFORM_BARS;
        let end_f = (((i + 1) * total_frames) / WAVEFORM_BARS).max(start_f + 1).min(total_frames);
        let step = ((end_f - start_f) / 256).max(1);
        let mut sum_sq = 0.0f32;
        let mut peak = 0.0f32;
        let mut count = 0u32;
        let mut f = start_f;
        while f < end_f {
            let s = samples[f * ch].abs();
            sum_sq += s * s;
            if s > peak {
                peak = s;
            }
            count += 1;
            f += step;
        }
        let rms = if count > 0 { (sum_sq / count as f32).sqrt() } else { 0.0 };
        let val = rms * 0.65 + peak * 0.35;
        *slot = val;
        if val > max_bar {
            max_bar = val;
        }
    }
    let bar_norm = max_bar.max(0.01);
    for (dst, &v) in bars.iter_mut().zip(raw_bars.iter()) {
        let n = (v / bar_norm).clamp(0.0, 1.0).powf(0.62);
        *dst = (0.12 + n * 0.88).clamp(0.12, 1.0);
    }

    // 2. 40Hz (25ms) RMS envelope for real-time playhead & orb audio-reactive glow
    let sr = u64::from(clip.sample_rate().max(1));
    let frames_per_bucket = ((sr * RMS_BUCKET_MS) / 1000).max(1) as usize;
    let bucket_count = total_frames.div_ceil(frames_per_bucket).min(24_000);
    let mut rms_env = Vec::with_capacity(bucket_count);
    let mut max_env = 0.0f32;
    for b in 0..bucket_count {
        let start_f = b * frames_per_bucket;
        let end_f = (start_f + frames_per_bucket).min(total_frames);
        let step = ((end_f - start_f) / 64).max(1);
        let mut sum_sq = 0.0f32;
        let mut count = 0u32;
        let mut f = start_f;
        while f < end_f {
            let s = samples[f * ch];
            sum_sq += s * s;
            count += 1;
            f += step;
        }
        let rms = if count > 0 { (sum_sq / count as f32).sqrt() } else { 0.0 };
        if rms > max_env {
            max_env = rms;
        }
        rms_env.push(rms);
    }
    let env_norm = max_env.max(0.015);
    for v in &mut rms_env {
        *v = (*v / env_norm).clamp(0.0, 1.0).powf(0.68);
    }

    (bars, rms_env)
}

fn guess_audio_ext(mime: Option<&str>, filename: Option<&str>) -> Option<String> {
    if let Some(m) = mime {
        let low = m.to_ascii_lowercase();
        if low.contains("ogg") || low.contains("opus") {
            return Some("ogg".to_owned());
        }
        if low.contains("mpeg") || low.contains("mp3") {
            return Some("mp3".to_owned());
        }
        if low.contains("mp4") || low.contains("m4a") || low.contains("aac") {
            return Some("m4a".to_owned());
        }
        if low.contains("wav") {
            return Some("wav".to_owned());
        }
        if low.contains("flac") {
            return Some("flac".to_owned());
        }
        if low.contains("webm") {
            return Some("webm".to_owned());
        }
    }
    if let Some(f) = filename
        && let Some((_, ext)) = f.rsplit_once('.')
        && !ext.is_empty()
    {
        return Some(ext.to_ascii_lowercase());
    }
    Some("ogg".to_owned())
}
