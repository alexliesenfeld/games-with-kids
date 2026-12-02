// Animated water surface: scrolling pixel-art waves (the 16x16 water texture
// tiles in world space), a fresnel blend between deep and shallow color, and a
// sun glint. Driven by WaterMaterial uniforms; group(3) in Bevy 0.18.

#import bevy_pbr::forward_io::VertexOutput
#import bevy_render::view::View

@group(0) @binding(0) var<uniform> view: View;

@group(3) @binding(0) var<uniform> params: vec4<f32>; // x = time, y = day factor
@group(3) @binding(1) var<uniform> sun: vec4<f32>;    // xyz = sun direction
@group(3) @binding(2) var water_tex: texture_2d<f32>;
@group(3) @binding(3) var water_sampler: sampler;

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let t = params.x;
    let day = params.y;

    // world-space UVs so the wave pattern is stable as tiles bob
    let uv = in.world_position.xz * 0.25 + vec2<f32>(t * 0.018, t * 0.011);
    let tex = textureSample(water_tex, water_sampler, uv).rgb;

    // fresnel: steeper view = deeper color, grazing view = sky reflection
    let n = normalize(in.world_normal);
    let view_dir = normalize(view.world_position - in.world_position.xyz);
    let fres = pow(1.0 - max(dot(view_dir, n), 0.0), 3.0);

    let deep = vec3<f32>(0.10, 0.30, 0.55);
    let shallow = tex * vec3<f32>(0.55, 0.85, 1.15);
    var col = mix(deep, shallow, 0.35 + 0.65 * fres);

    // sun glint: soft, wide specular (the old pow(220) was so tight that
    // highlights popped in and out with every camera move = flicker)
    let sun_dir = normalize(sun.xyz);
    let refl = reflect(-view_dir, n);
    let glint = pow(max(dot(refl, sun_dir), 0.0), 60.0) * 0.9 * day;
    col += vec3<f32>(1.0, 0.95, 0.8) * glint;

    // slow, calm sparkle — no hard strobing
    let sparkle = step(0.975, tex.b) * 0.15 * (0.5 + 0.5 * sin(t * 1.5 + in.world_position.x * 3.1));
    col += vec3<f32>(sparkle) * day;

    return vec4<f32>(col, 0.82);
}
