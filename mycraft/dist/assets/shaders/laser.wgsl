// Laser beam: real cylindrical glow computed from beam geometry.
// Rendered additively on a stretched cube. Stripes flow along the beam axis.

@group(3) @binding(0) var<uniform> color_time: vec4<f32>; // rgb color, a = time
@group(3) @binding(1) var<uniform> beam_start: vec4<f32>; // xyz beam start
@group(3) @binding(2) var<uniform> beam_dir: vec4<f32>;   // xyz unit dir, a = freq

struct LaserOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) world_position: vec4<f32>,
}

@fragment
fn fragment(in: LaserOutput) -> @location(0) vec4<f32> {
    let col0 = color_time.rgb;
    let t = color_time.a;
    let start = beam_start.xyz;
    let dir = normalize(beam_dir.xyz);
    let freq = beam_dir.a;

    let rel = in.world_position.xyz - start;
    let along = dot(rel, dir);
    let perp = rel - dir * along;
    let r = length(perp);

    // cylindrical glow: hot core, soft falloff
    let core = exp(-r * r * 14.0);
    let glow = exp(-r * r * 3.0);

    // energy stripes flowing along the beam + bright pulses racing to the target
    let stripes = 0.65 + 0.35 * sin(along * freq - t * 30.0);
    let pulse = pow(max(sin(along * freq * 0.22 - t * 10.0), 0.0), 5.0);

    let col = col0 * (glow * stripes * 1.4 + pulse * glow * 1.2)
        + vec3<f32>(1.0) * core * 1.1;
    return vec4<f32>(col * 2.4, 1.0);
}
