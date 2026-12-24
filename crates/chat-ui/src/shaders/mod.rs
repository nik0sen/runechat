// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

//! Custom WGSL element shaders styled with Monokai Pro glass & specular lighting.

use std::sync::OnceLock;

use rune::{Color, ElementShader, Live, ShaderSpec};

use crate::theme::Palette;

pub const WAVEFORM_BARS: usize = 40;

const VOICE_WAVEFORM_WGSL: &str = include_str!("voice_waveform.wgsl");
const VOICE_PLAY_ORB_WGSL: &str = include_str!("voice_play_orb.wgsl");
const VOICE_RECORD_WAVE_WGSL: &str = include_str!("voice_record_wave.wgsl");

fn voice_waveform_spec() -> &'static ShaderSpec {
    static SPEC: OnceLock<ShaderSpec> = OnceLock::new();
    SPEC.get_or_init(|| ShaderSpec::new(VOICE_WAVEFORM_WGSL))
}

fn voice_play_orb_spec() -> &'static ShaderSpec {
    static SPEC: OnceLock<ShaderSpec> = OnceLock::new();
    SPEC.get_or_init(|| ShaderSpec::new(VOICE_PLAY_ORB_WGSL))
}

fn voice_record_wave_spec() -> &'static ShaderSpec {
    static SPEC: OnceLock<ShaderSpec> = OnceLock::new();
    SPEC.get_or_init(|| ShaderSpec::new(VOICE_RECORD_WAVE_WGSL))
}

/// Prewarm all RuneChat shaders on startup so first render has zero pipeline compile hitch.
pub fn all_prewarm_shaders() -> Vec<ShaderSpec> {
    vec![
        voice_waveform_spec().clone(),
        voice_play_orb_spec().clone(),
        voice_record_wave_spec().clone(),
    ]
}

#[inline]
fn linear_to_srgb_channel(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    if x <= 0.003_130_8 {
        12.92 * x
    } else {
        1.055 * x.powf(1.0 / 2.4) - 0.055
    }
}

#[inline]
fn rgb(c: Color) -> [f32; 3] {
    [
        linear_to_srgb_channel(c.r),
        linear_to_srgb_channel(c.g),
        linear_to_srgb_channel(c.b),
    ]
}

/// Builds the GPU waveform shader for a voice note bubble.
///
/// When `is_active` is true, `progress` and `live_level` bind directly to `Live<f32>` tracks
/// for zero-rebuild 120fps sweeping & audio-reactive bloom. When paused/idle, `clock(false)`
/// keeps the window at 0% GPU/CPU usage.
#[allow(clippy::too_many_arguments)]
pub fn voice_waveform_shader(
    bars: &[f32; WAVEFORM_BARS],
    is_active: bool,
    is_playing: bool,
    progress_live: &Live<f32>,
    level_live: &Live<f32>,
    hover_x_live: &Live<f32>,
    is_hovered_track: bool,
    accent: Color,
    crest: Color,
    pal: &Palette,
) -> ElementShader {
    let acc = rgb(accent);
    let cr = rgb(crest);
    let unp = rgb(if pal.dark {
        pal.fg_muted
    } else {
        pal.border_strong
    });
    let bg = rgb(pal.bg_mid);

    let mut sh = ElementShader::new(voice_waveform_spec());
    if is_active {
        sh = sh.live_f32(progress_live).live_f32(level_live);
    } else {
        sh = sh.uniform_f32(0.0).uniform_f32(0.0);
    }
    if is_hovered_track {
        sh = sh.live_f32(hover_x_live);
    } else {
        sh = sh.uniform_f32(-1.0);
    }

    sh = sh
        .uniform_f32(if is_playing { 1.0 } else { 0.0 })
        .uniform_f32(if is_active { 1.0 } else { 0.0 })
        .uniform_f32(if pal.dark { 1.0 } else { 0.0 })
        .uniform_f32(acc[0])
        .uniform_f32(acc[1])
        .uniform_f32(acc[2])
        .uniform_f32(cr[0])
        .uniform_f32(cr[1])
        .uniform_f32(cr[2])
        .uniform_f32(unp[0])
        .uniform_f32(unp[1])
        .uniform_f32(unp[2])
        .uniform_f32(bg[0])
        .uniform_f32(bg[1])
        .uniform_f32(bg[2])
        .uniform_f32(WAVEFORM_BARS as f32);

    for &h in bars {
        sh = sh.uniform_f32(h.clamp(0.10, 1.0));
    }

    sh.clock(is_playing)
}

/// Builds the luminous circular orb shader behind the Play/Pause icon.
pub fn voice_play_orb_shader(
    is_active: bool,
    is_playing: bool,
    level_live: &Live<f32>,
    accent: Color,
    crest: Color,
    pal: &Palette,
) -> ElementShader {
    let acc = rgb(accent);
    let cr = rgb(crest);
    let surf = rgb(pal.bg_mid);
    let mut sh = ElementShader::new(voice_play_orb_spec())
        .uniform_f32(if is_playing { 1.0 } else { 0.0 })
        .uniform_f32(if is_active { 1.0 } else { 0.0 });
    sh = if is_active {
        sh.live_f32(level_live)
    } else {
        sh.uniform_f32(0.0)
    };
    sh.uniform_f32(if pal.dark { 1.0 } else { 0.0 })
        .uniform_f32(acc[0])
        .uniform_f32(acc[1])
        .uniform_f32(acc[2])
        .uniform_f32(cr[0])
        .uniform_f32(cr[1])
        .uniform_f32(cr[2])
        .uniform_f32(surf[0])
        .uniform_f32(surf[1])
        .uniform_f32(surf[2])
        .clock(is_playing)
}

/// Builds the live animated acoustic spectrum shader for active voice recording.
pub fn voice_record_wave_shader(is_encoding: bool, pal: &Palette) -> ElementShader {
    let r = rgb(pal.red);
    let o = rgb(pal.orange);
    ElementShader::new(voice_record_wave_spec())
        .uniform_f32(if is_encoding { 1.0 } else { 0.0 })
        .uniform_f32(if pal.dark { 1.0 } else { 0.0 })
        .uniform_f32(r[0])
        .uniform_f32(r[1])
        .uniform_f32(r[2])
        .uniform_f32(o[0])
        .uniform_f32(o[1])
        .uniform_f32(o[2])
        .clock(true)
}
