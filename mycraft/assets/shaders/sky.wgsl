// Sky dome: gradient + sun disc + moon + stars + drifting clouds + distant
// mountain silhouettes. All driven by uniforms from SkyMaterial.

#import bevy_pbr::forward_io::VertexOutput

@group(3) @binding(0) var<uniform> sun_dir_day: vec4<f32>; // xyz sun dir, w = day factor
@group(3) @binding(1) var<uniform> zenith_color: vec4<f32>;
@group(3) @binding(2) var<uniform> horizon_color: vec4<f32>;
@group(3) @binding(3) var<uniform> misc: vec4<f32>; // x star alpha, yzw camera pos
@group(3) @binding(4) var<uniform> clock: vec4<f32>; // x = time, y = sunset factor

fn hash21(p: vec2<f32>) -> f32 {
    var q = fract(p * vec2<f32>(123.34, 456.21));
    q += dot(q, q + 45.32);
    return fract(q.x * q.y);
}

// smooth value noise
fn vnoise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (vec2<f32>(3.0) - 2.0 * f);
    let a = hash21(i);
    let b = hash21(i + vec2<f32>(1.0, 0.0));
    let c = hash21(i + vec2<f32>(0.0, 1.0));
    let d = hash21(i + vec2<f32>(1.0, 1.0));
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

fn fbm(p: vec2<f32>) -> f32 {
    var v = 0.0;
    var amp = 0.55;
    var q = p;
    for (var i = 0; i < 3; i++) {
        v += vnoise(q) * amp;
        q = q * 2.03 + vec2<f32>(17.3, 9.1);
        amp *= 0.5;
    }
    return v;
}

// cheap 2-octave variant for soft, low-frequency detail (perf: the sky dome
// covers the whole screen — fullscreen window = 4x the pixel cost, so every
// noise octave saved matters)
fn fbm2(p: vec2<f32>) -> f32 {
    return vnoise(p) * 0.65 + vnoise(p * 2.03 + vec2<f32>(17.3, 9.1)) * 0.3;
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let dir = normalize(in.world_position.xyz - misc.yzw);
    let day = sun_dir_day.w;
    let time = clock.x;
    let sunset = clock.y;

    // ---- base gradient ----
    var col = mix(horizon_color.rgb, zenith_color.rgb, pow(clamp(dir.y, 0.0, 1.0), 0.55));
    // below the horizon the dome keeps the horizon color: that is exactly the
    // fog color the far lowland fades into, so ground, fog and sky meet
    // seamlessly (the old darkening showed as a dark band under the sky)

    // ---- sun disc + glow ----
    let sd = max(dot(dir, normalize(sun_dir_day.xyz)), 0.0);
    let sun_up = clamp(day * 3.0, 0.0, 1.0);
    col += vec3<f32>(1.0, 0.88, 0.6) * pow(sd, 600.0) * 3.0 * sun_up;
    col += vec3<f32>(1.0, 0.55, 0.25) * pow(sd, 10.0) * 0.22 * sun_up;

    // ---- sunset/moonrise glow band hugging the horizon, centered on the sun's azimuth ----
    let horiz_glow = pow(max(1.0 - abs(dir.y) * 3.4, 0.0), 2.0);
    let sun_az = max(dot(normalize(vec3<f32>(dir.x, 0.0, dir.z)), normalize(vec3<f32>(sun_dir_day.x, 0.0, sun_dir_day.z))), 0.0);
    col += vec3<f32>(1.0, 0.48, 0.2) * horiz_glow * pow(sun_az, 5.0) * sunset * (0.3 + 0.7 * day) * 0.85;

    // ---- moon (with faint crater dimming inside the disc) ----
    let md = max(dot(dir, normalize(-sun_dir_day.xyz)), 0.0);
    let moon_disc = pow(md, 1200.0);
    if (moon_disc > 0.005) {
        let crat = vnoise(vec2<f32>(dir.x * 900.0, dir.y * 900.0) + vec2<f32>(7.7, 3.1));
        let crater_dim = 1.0 - 0.45 * smoothstep(0.45, 0.75, crat);
        col += vec3<f32>(0.85, 0.92, 1.0) * moon_disc * 2.5 * crater_dim * (1.0 - sun_up);
    }
    col += vec3<f32>(0.5, 0.6, 0.9) * pow(md, 24.0) * 0.08 * (1.0 - sun_up);

    // ---- stars ----
    let star_alpha = misc.x;
    if (star_alpha > 0.01 && dir.y > 0.02) {
        let sp = dir.xz / (abs(dir.y) + 0.25) * 30.0;
        let cell = floor(sp);
        let st = hash21(cell);
        let f = fract(sp) - vec2<f32>(0.5, 0.5);
        let star = smoothstep(0.09, 0.0, length(f)) * step(0.978, st);
        // twinkle: each star pulses on its own clock
        let tw = 0.7 + 0.3 * sin(time * (1.5 + st * 4.0) + st * 40.0);
        col += vec3<f32>(star * star_alpha * tw * clamp(dir.y * 3.0, 0.0, 1.0));

        // ---- milky way: a faint noise-lit band across the night sky ----
        let bp = vec2<f32>(dir.x * 0.81 - dir.z * 0.59, dir.x * 0.59 + dir.z * 0.81);
        let band = exp(-abs(bp.y + 0.22 * sin(bp.x * 0.6)) * 2.6);
        let neb = fbm2(vec2<f32>(bp.x * 2.0, bp.y * 7.0) + vec2<f32>(3.3, 8.1));
        col += vec3<f32>(0.45, 0.38, 0.62) * band * (0.35 + 0.65 * neb)
            * star_alpha * 0.3 * clamp(dir.y * 3.0, 0.0, 1.0);

        // ---- occasional shooting star ----
        let period = 16.0;
        let cyc = floor(time / period);
        let h = hash21(vec2<f32>(cyc, 7.31));
        if (h > 0.6) {
            let lt = fract(time / period);
            if (lt < 0.22) {
                let hx = -6.0 + lt / 0.22 * 12.0; // head sweeps across the sky
                let hy = 4.0 + h * 10.0;
                let tail = smoothstep(hx + 2.5, hx, sp.x); // bright head, fading tail
                let band = smoothstep(0.10, 0.0, abs(sp.y - hy));
                let head = smoothstep(0.16, 0.0, length(sp - vec2<f32>(hx, hy)));
                let s = (band * tail + head * 1.6) * star_alpha;
                col += vec3<f32>(s, s * 0.95, s * 0.8);
            }
        }
    }

    // ---- drifting VOXEL clouds (chunky Minecraft-style, projected onto a
    // virtual plane; sampling is quantized to cells so the cloud masses read
    // as blocky slabs instead of soft wisps) ----
    if (dir.y > 0.03) {
        let plane = dir.xz / dir.y; // perspective projection
        let cell = 0.42; // cloud "block" size in plane space
        let p1 = floor((plane * 0.55 + vec2<f32>(time * 0.015, time * 0.006)) / cell) * cell;
        let p2 = floor((plane * 1.3 + vec2<f32>(time * -0.022, time * 0.004) + vec2<f32>(40.0, 0.0)) / cell) * cell;
        let c = fbm(p1) * 0.65 + fbm2(p2) * 0.35;
        // near-binary coverage → crisp blocky outlines (a touch of softness
        // via a second threshold for a two-level opacity like Minecraft)
        let cloud = step(0.52, c) * 0.75 + step(0.60, c) * 0.25;
        // cloud color: white at noon, slate at night, pink at sunset
        let cloud_day = vec3<f32>(0.98, 0.99, 1.0);
        let cloud_night = vec3<f32>(0.10, 0.12, 0.19);
        let cloud_sunset = vec3<f32>(1.0, 0.62, 0.45);
        var cc = mix(cloud_night, cloud_day, day);
        cc = mix(cc, cloud_sunset, sunset * 0.7);
        let fade = smoothstep(0.03, 0.18, dir.y); // fade near horizon
        col = mix(col, cc, cloud * fade * 0.85);
    }

    // ---- distant mountain silhouettes on the horizon (skipped entirely
    // when looking well above it — saves the fbm calls per pixel). Jagged
    // ranges in hazy blue: aerial perspective pulls them toward the horizon
    // color (= the fog color), and their bases dissolve into the haze — the
    // old flat, dark-green bands read as a wall under the sky. ----
    if (dir.y < 0.2) {
    // seamless around the full circle (atan2 azimuth had a cut at ±180°)
    let ring = normalize(dir.xz);
    // far range: ridged noise → sharp peaks of varied height
    let pk = 1.0 - abs(2.0 * fbm(ring * 3.1 + vec2<f32>(3.7, 1.3)) - 1.0);
    let far_h = 0.015 + 0.075 * pk * pk;
    // near range: low rolling hills
    let near_h = 0.006 + 0.028 * fbm(ring * 5.3 + vec2<f32>(11.2, 4.9));
    let above = step(0.0, dir.y);
    let far_ridge = smoothstep(far_h + 0.004, far_h - 0.004, dir.y) * above;
    let near_ridge = smoothstep(near_h + 0.003, near_h - 0.003, dir.y) * above;
    let base_haze = smoothstep(0.0, 0.035, dir.y);
    let far_tint = mix(vec3<f32>(0.18, 0.22, 0.36), vec3<f32>(0.46, 0.56, 0.76), day);
    let near_tint = mix(vec3<f32>(0.07, 0.10, 0.15), vec3<f32>(0.34, 0.46, 0.44), day);
    let far_col = mix(horizon_color.rgb, far_tint, 0.15 + 0.35 * base_haze);
    let near_col = mix(horizon_color.rgb, near_tint, 0.2 + 0.4 * base_haze);
    col = mix(col, far_col, far_ridge);
    // snow caps only on the tallest peaks
    let snow = smoothstep(far_h - 0.012, far_h, dir.y) * far_ridge * smoothstep(0.05, 0.075, far_h);
    col = mix(col, mix(vec3<f32>(0.45, 0.5, 0.62), vec3<f32>(0.92, 0.95, 1.0), day), snow * 0.55);
    col = mix(col, near_col, near_ridge);
    }

    return vec4<f32>(col, 1.0);
}
