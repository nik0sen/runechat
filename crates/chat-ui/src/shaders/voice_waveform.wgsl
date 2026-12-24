// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

// GPU acoustic waveform instrument with live playhead bloom and scrub preview.
//
// Uniform layout (59 floats <= 64):
//   0: progress (live f32, 0..1)
//   1: live_level (live f32, 0..1 instantaneous PCM RMS)
//   2: hover_x (live f32, 0..1 or < 0 when idle)
//   3: is_playing (1.0 / 0.0)
//   4: is_active (1.0 / 0.0)
//   5: is_dark (1.0 / 0.0)
//   6..8: accent_rgb
//   9..11: crest_rgb (secondary harmonic highlight)
//   12..14: unplayed_rgb
//   15..17: bg_rgb
//   18: bar_count (40.0)
//   19..58: normalized bar heights [0.10..1.0]
@fragment
fn fs_main(in: RuneShaderIn) -> @location(0) vec4<f32> {
    let progress = clamp(rune_param(0u), 0.0, 1.0);
    let live_level = clamp(rune_param(1u), 0.0, 1.0);
    let hover_x = rune_param(2u);
    let is_playing = rune_param(3u);
    let is_active = rune_param(4u);
    let is_dark = rune_param(5u);

    let accent = vec3<f32>(rune_param(6u), rune_param(7u), rune_param(8u));
    let crest = vec3<f32>(rune_param(9u), rune_param(10u), rune_param(11u));
    let unplayed = vec3<f32>(rune_param(12u), rune_param(13u), rune_param(14u));
    let bg_col = vec3<f32>(rune_param(15u), rune_param(16u), rune_param(17u));
    let bar_count = max(rune_param(18u), 1.0);

    let sz = max(u_rune.size, vec2<f32>(80.0, 24.0));
    let px = in.uv * sz;
    let pad_x = 5.0;
    let usable_w = max(sz.x - pad_x * 2.0, 24.0);
    let tx = clamp((px.x - pad_x) / usable_w, 0.0, 1.0);
    let in_track = step(pad_x - 2.0, px.x) * step(px.x, sz.x - pad_x + 2.0);

    let cy = sz.y * 0.5;
    let dy = abs(px.y - cy);
    let mode_glow = mix(0.38, 1.0, is_dark);

    // Subtle horizontal acoustic centerline hair (etched instrument baseline)
    let base_u = dy / 0.65;
    let baseline = exp(-(base_u * base_u)) * in_track * mix(0.10, 0.14, is_active);
    var out_rgb = mix(unplayed, accent, is_active * 0.25);
    var out_a = baseline * mix(0.45, 0.7, is_dark);

    // Subtle ambient energy wash behind played section when active
    if (is_active > 0.5 && progress > 0.002) {
        let played_band = (1.0 - smoothstep(progress - 0.012, progress + 0.012, tx)) * in_track;
        let vf_u = dy / max(sz.y * 0.34, 1.0);
        let v_falloff = exp(-(vf_u * vf_u));
        let breath = 0.07 + 0.11 * live_level * is_playing;
        let wash_a = played_band * v_falloff * breath * mode_glow;
        let wash_rgb = mix(accent, crest, 0.22);
        let next_a = out_a + wash_a * (1.0 - out_a);
        if (next_a > 0.0001) {
            out_rgb = (out_rgb * out_a + wash_rgb * wash_a * (1.0 - out_a)) / next_a;
            out_a = next_a;
        }
    }

    // Analytical SDF rounded-capsule waveform bars
    let cell_w = usable_w / bar_count;
    let max_idx = i32(bar_count) - 1;
    let bi = clamp(i32(floor((px.x - pad_x) / cell_w)), 0, max_idx);
    let bx = pad_x + (f32(bi) + 0.5) * cell_w;
    let bar_tx = (f32(bi) + 0.5) / bar_count;
    let base_h = clamp(rune_param(19u + u32(bi)), 0.08, 1.0);

    // Subtle live acoustic lift near the active playhead + magnetic hover lift
    var h_boost = 0.0;
    if (is_playing > 0.5) {
        let hd = (bar_tx - progress) / 0.075;
        let head_env = exp(-(hd * hd));
        let wave_ripple = 0.5 + 0.5 * sin(u_rune.time * 8.5 - f32(bi) * 0.62);
        h_boost = h_boost + head_env * (0.06 + 0.22 * live_level) * (0.65 + 0.35 * wave_ripple);
    }
    if (hover_x >= 0.0) {
        let hv = (bar_tx - hover_x) / 0.042;
        h_boost = h_boost + exp(-(hv * hv)) * 0.12;
    }

    let hw = clamp(cell_w * 0.27, 0.95, 1.55);
    let max_hh = sz.y * 0.44;
    let hh = clamp((base_h + h_boost) * (sz.y * 0.41), hw + 0.7, max_hh);
    let seg_hh = max(hh - hw, 0.0);
    let q = vec2<f32>(abs(px.x - bx), max(dy - seg_hh, 0.0));
    let bar_sdf = length(q) - hw;
    let aa = 0.72;
    let bar_mask = (1.0 - smoothstep(-aa, aa, bar_sdf)) * in_track;

    if (bar_mask > 0.001) {
        // Continuous sub-pixel played fill across the active bar (zero stair-stepping)
        let played_frac = select(
            0.0,
            1.0 - smoothstep(progress - 0.004, progress + 0.004, tx),
            is_active > 0.5
        );
        let v_norm = clamp(dy / max(hh, 1.0), 0.0, 1.0);
        let top_sheen = 1.0 - smoothstep(-0.7, 0.2, (px.y - cy) / max(hh, 1.0));

        // Played bar: rich Monokai accent transitioning to bright harmonic crest at tips
        let played_core = mix(accent, crest, v_norm * 0.38);
        let played_lit = mix(played_core, vec3<f32>(1.0, 0.99, 0.96), top_sheen * mix(0.06, 0.18, is_dark));

        // Unplayed bar: crisp etched translucent capsule with subtle top highlight
        let unplayed_lit = mix(unplayed, mix(unplayed, vec3<f32>(1.0), 0.22), top_sheen * 0.35);

        var bar_rgb = mix(unplayed_lit, played_lit, played_frac);
        var bar_a = mix(mix(0.46, 0.54, is_dark), 0.98, played_frac);

        // Hover scrub range preview: softly illuminate bars between playhead and cursor
        if (hover_x >= 0.0) {
            let lo = min(progress, hover_x);
            let hi = max(progress, hover_x);
            let in_preview = step(lo, bar_tx) * step(bar_tx, hi);
            let nh = (bar_tx - hover_x) / 0.032;
            let near_hov = exp(-(nh * nh));
            let preview_tint = mix(accent, crest, 0.3);
            bar_rgb = mix(bar_rgb, preview_tint, in_preview * (1.0 - played_frac) * 0.52 + near_hov * 0.35);
            bar_a = max(bar_a, in_preview * 0.78 + near_hov * 0.2);
        }

        // Playhead proximity hot-spot glow on the exact bar being spoken
        if (is_playing > 0.5) {
            let pr = (tx - progress) / 0.025;
            let prox = exp(-(pr * pr));
            bar_rgb = mix(bar_rgb, vec3<f32>(1.0, 0.99, 0.96), prox * (0.14 + 0.22 * live_level) * is_dark);
        }

        let src_a = bar_mask * clamp(bar_a, 0.0, 1.0);
        let next_a = src_a + out_a * (1.0 - src_a);
        if (next_a > 0.0001) {
            out_rgb = (bar_rgb * src_a + out_rgb * out_a * (1.0 - src_a)) / next_a;
            out_a = next_a;
        }
    }

    // Hover scrub hairline (crisp vertical guide under cursor)
    if (hover_x >= 0.0) {
        let hov_px = pad_x + clamp(hover_x, 0.0, 1.0) * usable_w;
        let lx = (px.x - hov_px) / 0.95;
        let line_x = exp(-(lx * lx));
        let v_taper = 1.0 - smoothstep(sz.y * 0.30, sz.y * 0.49, dy);
        let hov_a = line_x * v_taper * 0.55;
        let hov_rgb = mix(accent, vec3<f32>(1.0, 0.99, 0.97), 0.35);
        let next_a = hov_a + out_a * (1.0 - hov_a);
        if (next_a > 0.0001) {
            out_rgb = (hov_rgb * hov_a + out_rgb * out_a * (1.0 - hov_a)) / next_a;
            out_a = next_a;
        }
    }

    // Active playhead beam + radial corona bloom
    if (is_active > 0.5) {
        let head_px = pad_x + progress * usable_w;
        let dx_h = abs(px.x - head_px);
        let v_taper = 1.0 - smoothstep(sz.y * 0.36, sz.y * 0.50, dy);
        let nu = dx_h / 1.05;
        let needle = exp(-(nu * nu)) * v_taper * 0.92;
        let corona = exp(-dx_h * 0.13) * exp(-dy * 0.085) * (0.16 + 0.34 * live_level * is_playing) * mode_glow;
        let beam_a = clamp(needle + corona, 0.0, 0.96);
        let beam_rgb = mix(accent, vec3<f32>(1.0, 0.99, 0.96), clamp(needle * 0.55, 0.0, 0.55));
        let next_a = beam_a + out_a * (1.0 - beam_a);
        if (next_a > 0.0001) {
            out_rgb = (beam_rgb * beam_a + out_rgb * out_a * (1.0 - beam_a)) / next_a;
            out_a = next_a;
        }
    }

    let final_rgb = mix(bg_col, clamp(out_rgb, vec3<f32>(0.0), vec3<f32>(1.0)), step(0.0001, out_a));
    return rune_from_srgb(vec4<f32>(final_rgb, clamp(out_a, 0.0, 1.0)));
}
