// Flames, their smoke, sparks and steam, on squares that face the camera.
// See fire.rs for the inputs. Output is premultiplied by alpha.
import bevy_pbr::render::{
    forward_io::VertexOutput,
    mesh_functions,
    mesh_view_bindings::{globals, view},
    view_transformations::depth_ndc_to_view_z,
};

@if(DEPTH_PREPASS)
import bevy_pbr::prepass::utils::prepass_depth;
@if(DISTANCE_FOG)
import bevy_pbr::render::{mesh_view_bindings::fog, pbr_functions::apply_fog};

struct Air {
    lit: vec4<f32>,
    shade: vec4<f32>,
    /// Towards the sun.
    sun: vec4<f32>,
    /// Where flames lean.
    wind: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> air: Air;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var noise: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var noise_sampler: sampler;

// As `Kind` in fire.rs.
const IS_JET = 1u;
const IS_BILLOW = 2u;
const IS_STEAM = 3u;
const IS_SPARKS = 4u;
const IS_HALO = 5u;

fn cloudy(at: vec2<f32>) -> f32 {
    return textureSampleLevel(noise, noise_sampler, at, 0.0).a;
}

/// Metres behind this to whatever is solid.
fn room(in: VertexOutput) -> f32 {
@if(DEPTH_PREPASS) {
    return -depth_ndc_to_view_z(prepass_depth(in.position, 0u)) + depth_ndc_to_view_z(in.position.z);
}
    return 99.0;
}

/// How much of something this far away the air lets through.
fn through(in: VertexOutput) -> f32 {
@if(DISTANCE_FOG)
    return 1.0 - apply_fog(fog, vec4(0.0, 0.0, 0.0, 1.0), in.world_position.xyz, view.world_position, in.position.xy).g / max(fog.base_color.g, 1e-4);
    return 1.0;
}

/// Hot gas from dark red to yellow. It hides a little of what is behind it, or
/// by day nobody would see it.
fn blaze(heat: f32, in: VertexOutput) -> vec4<f32> {
    let h = saturate(heat);
    let red = vec3(0.60, 0.065, 0.006) * smoothstep(0.0, 0.30, h);
    let orange = vec3(1.9, 0.50, 0.035) * smoothstep(0.15, 0.70, h);
    let yellow = vec3(2.2, 1.35, 0.27) * smoothstep(0.55, 1.0, h);
    return vec4(red + orange + yellow, 0.88 * smoothstep(0.0, 0.45, h)) * through(in);
}

/// One tongue: around `middle`, `high` of the square, `wide` at its foot.
fn tongue(x: f32, up: f32, middle: f32, high: f32, wide: f32) -> f32 {
    let t = up / high;
    // Round at the foot, drawn out to a point.
    let half = wide * sqrt(saturate(t * 5.0 + 0.10)) * pow(saturate(1.0 - t), 0.75);
    return saturate(1.0 - abs(x - middle * (1.0 - 0.4 * t)) / max(half, 0.001)) * step(t, 1.0);
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let p = in.uv * 2.0 - 1.0;
    let r2 = dot(p, p);
    let tag = mesh_functions::get_tag(in.instance_index);
    let age = f32(tag & 0xfffu) / 4095.0;
    let seed = f32((tag >> 12u) & 0xffu) / 256.0;
    let kind = (tag >> 20u) & 15u;
    let much = f32(tag >> 24u) / 255.0;
    let t = globals.time;
    let back = normalize(in.world_normal);
    let right = normalize(cross(vec3(0.0, 1.0, 0.0), back));

    if kind <= IS_JET {
        let up = 1.0 - in.uv.y;
        // The wind bends it, and it sways.
        let lean = dot(right, air.wind.xyz) * 0.34 * up * up;
        let sway = cloudy(vec2(seed * 7.0 + t * 0.06, seed * 3.0 + up * 0.10 - t * 0.16)) - 0.5;
        let fine = cloudy(vec2(p.x * 0.30 + seed * 5.0, in.uv.y * 0.24 + t * 0.47 + seed * 9.0)) - 0.5;
        // Its edges curl, which shows from near.
        let curl = vec2(
            cloudy(vec2(p.x * 0.85 + seed * 3.0, in.uv.y * 0.60 + t * 0.95)),
            cloudy(vec2(p.x * 0.85 - seed * 4.0 + 0.5, in.uv.y * 0.60 + t * 0.80)),
        ) - 0.5;
        let x = p.x - lean - (sway * 0.95 + fine * 0.42 + curl.x * 0.50) * up - curl.x * 0.10;
        // Tongues side by side, each of which shoots up and dies down by itself.
        var body = 0.0;
        for (var k = 0u; k < 5u; k++) {
            let own = fract(seed * 7.31 + f32(k) * 0.618);
            let pulse = cloudy(vec2(own * 5.0, t * (0.16 + 0.09 * own) + own * 11.0));
            let middle = (f32(k) - 2.0) * 0.27 + (own - 0.5) * 0.22;
            // The outer ones are lower: together they make a fire, not a fence.
            let high = (0.25 + 0.95 * pulse) * (1.0 - 0.70 * middle * middle) * (0.75 + 0.3 * much);
            let one = tongue(x, up, middle, high, 0.25 + 0.17 * own);
            body = body + one - body * one;
        }
        // Holes eaten into it that rush upwards, more of them at the top.
        let torn = cloudy(vec2(x * 0.34 - seed * 3.0, in.uv.y * 0.30 + t * 0.62 + seed * 2.0)) * 0.6
            + cloudy(vec2(x * 0.80 + seed * 5.0, in.uv.y * 0.62 + t * 1.15)) * 0.4;
        // Streaks of hotter gas in it.
        let streak = cloudy(vec2(x * 1.35 + curl.y * 0.25 + seed * 6.0, in.uv.y * 0.36 + t * 0.72));
        let rent = 1.0 - smoothstep(0.22, 0.72, torn * 0.72 + streak * 0.28);
        body = saturate(body * 1.85 - rent * (0.50 + 1.15 * up)) * (0.52 + 0.80 * smoothstep(0.25, 0.70, streak));
        let foot = smoothstep(0.0, 0.10, up - 0.10 * p.x * p.x);
        let soft = saturate(room(in) / 0.5);
        var heat = body * (1.0 - 0.60 * up) * foot * soft;
        if kind == IS_JET {
            // Brightest where it leaves the window.
            heat += 0.7 * smoothstep(0.45, 0.0, length(vec2(p.x * 1.2, up - 0.16))) * soft * foot;
        }
        return blaze(heat * smoothstep(0.0, 0.25, much), in);
    }
    if kind == IS_SPARKS {
        var heat = 0.0;
        for (var k = 0u; k < 9u; k++) {
            let way = seed * 40.0 + f32(k) * 2.4;
            let own = fract(seed * 9.7 + f32(k) * 0.618);
            // Each winds its way up.
            let wind = vec2(sin(way * 3.0 + age * 9.0), cos(way * 2.0 + age * 7.0)) * 0.06;
            let spark = vec2(cos(way), sin(way * 1.7)) * (0.15 + 0.75 * age) * own + wind;
            let size = 0.020 + 0.016 * own;
            heat += smoothstep(size, 0.0, distance(p, spark)) * step(age, 0.45 + 0.55 * own);
        }
        return blaze(heat * (1.1 - age), in) * vec4(1.3, 1.3, 1.3, 0.3);
    }
    if kind == IS_HALO {
        let near = saturate(1.0 - r2);
        return vec4(vec3(1.0, 0.36, 0.085) * near * near * near * 0.085 * much * saturate(room(in) / 6.0 + 0.15), 0.0);
    }

    // Smoke: lumps upon lumps that roll as they rise, lit as if they were round.
    let steam = kind == IS_STEAM;
    let at = p * 0.20 + vec2(seed * 7.13, seed * 3.71);
    let roll = vec2(0.0, age * 0.34);
    let low = cloudy(at + roll);
    let mid = cloudy(at * 2.3 + roll * 1.9 + 0.37);
    let n = low * 0.62 + mid * 0.38;
    // A steeper lump looks up, down or aside.
    let e = 0.018;
    let bend = vec2(
        cloudy(at + roll + vec2(e, 0.0)) * 0.62 + cloudy((at + vec2(e, 0.0)) * 2.3 + roll * 1.9 + 0.37) * 0.38 - n,
        cloudy(at + roll + vec2(0.0, e)) * 0.62 + cloudy((at + vec2(0.0, e)) * 2.3 + roll * 1.9 + 0.37) * 0.38 - n,
    ) / e;
    var alpha = smoothstep(0.0, 0.42, (1.0 - r2) * 1.20 - (1.0 - n) * (0.95 + 0.55 * age));
    alpha *= smoothstep(0.0, 0.05, age) * pow(1.0 - age, 1.1) * select(0.80, 0.42, steam);
    alpha *= saturate(room(in) / 1.5);
    alpha *= saturate((-depth_ndc_to_view_z(in.position.z) - 1.5) / 9.0);

    let high = cross(back, right);
    let flat = vec3(p.x, -p.y, sqrt(max(1.0 - r2, 0.0)) + 0.35) + vec3(-bend.x, bend.y, 0.0) * 0.16;
    let normal = normalize(right * flat.x + high * flat.y + back * flat.z);
    let light = saturate(dot(normal, air.sun.xyz) * 0.5 + 0.46 + 0.16 * normal.y + (n - 0.5) * 0.5);
    var color = mix(air.shade.rgb, air.lit.rgb, light);
    if steam {
        color *= 1.05;
    } else {
        // Black over the flames, browner and then grey as it thins.
        let stuff = mix(vec3(0.050, 0.043, 0.039), vec3(0.19, 0.175, 0.165), smoothstep(0.0, 0.5, age));
        color *= mix(stuff, vec3(0.34, 0.335, 0.33), smoothstep(0.35, 1.0, age));
        // The fire below shines on its underside.
        let lower = saturate(0.45 - normal.y * 0.75);
        color += vec3(0.60, 0.15, 0.022) * lower * much * (smoothstep(0.07, 0.0, age) + 0.06 * smoothstep(0.35, 0.0, age)) * (0.3 + n);
    }
@if(DISTANCE_FOG)
    color = apply_fog(fog, vec4(color, 1.0), in.world_position.xyz, view.world_position, in.position.xy).rgb;
    return vec4(color * alpha, alpha);
}
