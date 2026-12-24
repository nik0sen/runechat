// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

// Luminous acoustic orb backing the voice note play/pause control.
//
// Uniform layout:
//   0: is_playing (1.0 / 0.0)
//   1: is_active (1.0 / 0.0)
//   2: live_level (live f32, 0..1)
//   3: is_dark (1.0 / 0.0)
//   4..6: accent_rgb
//   7..9: crest_rgb
//   10..12: surface_rgb
@fragment
fn fs_main(in: RuneShaderIn) -> @location(0) vec4<f32> {
    let is_playing = rune_param(0u);
    let is_active = rune_param(1u);
    let live_level = clamp(rune_param(2u), 0.0, 1.0);
    let is_dark = rune_param(3u);

    let accent = vec3<f32>(rune_param(4u), rune_param(5u), rune_param(6u));
    let crest = vec3<f32>(rune_param(7u), rune_param(8u), rune_param(9u));
    let surface = vec3<f32>(rune_param(10u), rune_param(11u), rune_param(12u));

    let sz = max(u_rune.size, vec2<f32>(28.0, 28.0));
    let p = (in.uv - vec2<f32>(0.5, 0.5)) * sz;
    let d = length(p);
    let radius = min(sz.x, sz.y) * 0.5 - 3.5;
    let aa = 0.80;

    let body_mask = 1.0 - smoothstep(radius - aa, radius + aa, d);
    let radial = clamp(d / max(radius, 1.0), 0.0, 1.0);

    // Top-lit sculpted Monokai orb gradient with specular rim lighting
    let light_dir = normalize(vec2<f32>(-0.35, -0.94));
    let ndl = clamp(dot(p / max(radius, 1.0), light_dir), 0.0, 1.0);
    let top_spec = (ndl * ndl) * 0.26;

    var body_rgb = mix(accent, crest, radial * 0.22);
    body_rgb = mix(body_rgb, vec3<f32>(1.0, 0.99, 0.95), top_spec * mix(0.55, 1.0, is_dark));
    body_rgb = mix(body_rgb, surface, (1.0 - body_mask) * 0.0);

    // Crisp luminous rim
    let rim = smoothstep(radius - 1.6, radius - 0.25, d) * body_mask;
    let rim_col = mix(accent, vec3<f32>(1.0, 0.99, 0.96), mix(0.2, 0.42, is_dark));
    body_rgb = mix(body_rgb, rim_col, rim * (0.45 + 0.25 * is_active));

    // Outer acoustic corona + live expanding pulse ring while playing
    let outside = max(d - radius, 0.0);
    let mode_glow = mix(0.42, 1.0, is_dark);
    let corona = exp(-outside * 0.62) * (0.14 + 0.16 * is_active + 0.34 * live_level * is_playing) * mode_glow;

    var ripple = 0.0;
    if (is_playing > 0.5) {
        let phase = fract(u_rune.time * 0.72);
        let ring_r = radius + 0.4 + phase * 3.1;
        let dr = (d - ring_r) / 0.78;
        ripple = exp(-(dr * dr)) * (1.0 - phase) * (0.28 + 0.52 * live_level) * mode_glow;
    }

    let body_a = body_mask;
    let glow_a = clamp(corona + ripple, 0.0, 0.78) * (1.0 - body_mask);
    let out_a = clamp(body_a + glow_a, 0.0, 1.0);
    let glow_rgb = mix(accent, crest, 0.25);
    let out_rgb = select(
        glow_rgb,
        (body_rgb * body_a + glow_rgb * glow_a) / max(out_a, 0.0001),
        body_a > 0.001
    );

    return rune_from_srgb(vec4<f32>(clamp(out_rgb, vec3<f32>(0.0), vec3<f32>(1.0)), out_a));
}
