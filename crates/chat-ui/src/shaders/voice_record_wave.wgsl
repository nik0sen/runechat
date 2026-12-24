// SPDX-License-Identifier: LicenseRef-MITNC-1.1
// Rights-Reserved: TDM reserved under EU 2019/790 Art. 4(3), subject to LICENSE

// Live flowing acoustic spectrum ribbon for active PipeWire voice note recording.
//
// Uniform layout:
//   0: is_encoding (1.0 / 0.0)
//   1: is_dark (1.0 / 0.0)
//   2..4: red_rgb
//   5..7: orange_rgb
@fragment
fn fs_main(in: RuneShaderIn) -> @location(0) vec4<f32> {
    let is_encoding = rune_param(0u);
    let is_dark = rune_param(1u);
    let red = vec3<f32>(rune_param(2u), rune_param(3u), rune_param(4u));
    let orange = vec3<f32>(rune_param(5u), rune_param(6u), rune_param(7u));

    let sz = max(u_rune.size, vec2<f32>(80.0, 22.0));
    let px = in.uv * sz;
    let cy = sz.y * 0.5;
    let dy = abs(px.y - cy);
    let bars = 32.0;
    let pad_x = 4.0;
    let usable_w = max(sz.x - pad_x * 2.0, 20.0);
    let cell_w = usable_w / bars;
    let bi = clamp(i32(floor((px.x - pad_x) / cell_w)), 0, 31);
    let bx = pad_x + (f32(bi) + 0.5) * cell_w;
    let nx = (f32(bi) + 0.5) / bars;

    let t = u_rune.time;
    let edge_fade = smoothstep(0.0, 0.14, nx) * (1.0 - smoothstep(0.86, 1.0, nx));
    let pe = fract(nx - t * 0.75) - 0.5;
    let wave = select(
        0.24
            + 0.32 * (0.5 + 0.5 * sin(t * 5.2 - nx * 13.0))
            + 0.24 * (0.5 + 0.5 * sin(t * 8.7 + nx * 21.0))
            + 0.16 * (0.5 + 0.5 * cos(t * 3.4 - nx * 7.0)),
        0.22 + 0.45 * exp(-(pe * pe) * 18.0),
        is_encoding > 0.5
    );

    let hw = clamp(cell_w * 0.27, 1.05, 1.75);
    let hh = clamp(wave * edge_fade * (sz.y * 0.44), hw + 0.7, sz.y * 0.45);
    let seg_hh = max(hh - hw, 0.0);
    let d = length(vec2<f32>(abs(px.x - bx), max(dy - seg_hh, 0.0))) - hw;
    let mask = 1.0 - smoothstep(-0.7, 0.7, d);

    let col = mix(red, orange, clamp(dy / max(hh, 1.0) * 0.65 + nx * 0.25, 0.0, 1.0));
    let glow = exp(-dy * 0.12) * edge_fade * 0.14 * mix(0.4, 1.0, is_dark);
    let out_a = clamp(mask * 0.92 + glow * (1.0 - mask), 0.0, 1.0);
    return rune_from_srgb(vec4<f32>(col, out_a));
}
