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
    for (var i = 0; i < 4; i++) {
        v += vnoise(q) * amp;
        q = q * 2.03 + vec2<f32>(17.3, 9.1);
        amp *= 0.5;
    }
    return v;
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let dir = normalize(in.world_position.xyz - misc.yzw);
    let day = sun_dir_day.w;
    let time = clock.x;
    let sunset = clock.y;

    // ---- base gradient ----
    var col = mix(horizon_color.rgb, zenith_color.rgb, pow(clamp(dir.y, 0.0, 1.0), 0.55));
    // below-horizon: stay near the horizon color at grazing angles (the giant
    // ground slab hides most of this anyway; only a hair-thin band peeks past
    // its edge) and only darken well below the horizon line.
    let below = clamp(-dir.y * 2.0, 0.0, 1.0);
    col = mix(col, horizon_color.rgb * 0.55, below * below);

    // ---- sun disc + glow ----
    let sd = max(dot(dir, normalize(sun_dir_day.xyz)), 0.0);
    let sun_up = clamp(day * 3.0, 0.0, 1.0);
    col += vec3<f32>(1.0, 0.88, 0.6) * pow(sd, 600.0) * 3.0 * sun_up;
    col += vec3<f32>(1.0, 0.55, 0.25) * pow(sd, 10.0) * 0.22 * sun_up;

    // ---- moon ----
    let md = max(dot(dir, normalize(-sun_dir_day.xyz)), 0.0);
    col += vec3<f32>(0.85, 0.92, 1.0) * pow(md, 1200.0) * 2.5 * (1.0 - sun_up);
    col += vec3<f32>(0.5, 0.6, 0.9) * pow(md, 24.0) * 0.08 * (1.0 - sun_up);

    // ---- stars ----
    let star_alpha = misc.x;
    if (star_alpha > 0.01 && dir.y > 0.02) {
        let sp = dir.xz / (abs(dir.y) + 0.25) * 30.0;
        let cell = floor(sp);
        let st = hash21(cell);
        let f = fract(sp) - vec2<f32>(0.5, 0.5);
        let star = smoothstep(0.09, 0.0, length(f)) * step(0.978, st);
        col += vec3<f32>(star * star_alpha * clamp(dir.y * 3.0, 0.0, 1.0));
    }

    // ---- drifting clouds (projected onto a virtual plane) ----
    if (dir.y > 0.03) {
        let plane = dir.xz / dir.y; // perspective projection
        let p1 = plane * 0.55 + vec2<f32>(time * 0.015, time * 0.006);
        let p2 = plane * 1.3 + vec2<f32>(time * -0.022, time * 0.004) + vec2<f32>(40.0, 0.0);
        let c = fbm(p1) * 0.65 + fbm(p2) * 0.35;
        let cloud = smoothstep(0.48, 0.78, c);
        // cloud color: white at noon, slate at night, pink at sunset
        let cloud_day = vec3<f32>(0.98, 0.99, 1.0);
        let cloud_night = vec3<f32>(0.10, 0.12, 0.19);
        let cloud_sunset = vec3<f32>(1.0, 0.62, 0.45);
        var cc = mix(cloud_night, cloud_day, day);
        cc = mix(cc, cloud_sunset, sunset * 0.7);
        let fade = smoothstep(0.03, 0.18, dir.y); // fade near horizon
        col = mix(col, cc, cloud * fade * 0.85);
    }

    // ---- distant mountain silhouettes on the horizon ----
    let az = atan2(dir.z, dir.x);
    // far ridge: lighter, taller-frequency
    let far_h = 0.10 + 0.06 * fbm(vec2<f32>(az * 2.2, 3.7));
    let near_h = 0.045 + 0.05 * fbm(vec2<f32>(az * 3.4, 11.2));
    let far_ridge = smoothstep(far_h + 0.01, far_h - 0.01, dir.y) * step(0.0, dir.y);
    let near_ridge = smoothstep(near_h + 0.008, near_h - 0.008, dir.y) * step(0.0, dir.y);
    let ridge_far_col = mix(vec3<f32>(0.24, 0.33, 0.45), vec3<f32>(0.65, 0.72, 0.85), day);
    let ridge_near_col = mix(vec3<f32>(0.10, 0.15, 0.16), vec3<f32>(0.32, 0.44, 0.30), day);
    col = mix(col, ridge_far_col, far_ridge * 0.9);
    col = mix(col, ridge_near_col, near_ridge * 0.95);
    // snow caps on the far ridge tips
    let snow = smoothstep(far_h - 0.02, far_h, dir.y) * far_ridge;
    col = mix(col, mix(vec3<f32>(0.5, 0.55, 0.65), vec3<f32>(0.95, 0.97, 1.0), day), snow * 0.8);

    return vec4<f32>(col, 1.0);
}
