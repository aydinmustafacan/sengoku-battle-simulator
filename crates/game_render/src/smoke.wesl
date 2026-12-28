// Gun smoke, dust, spray and fire on camera-facing squares.
// See smoke.rs for the inputs. Output is premultiplied by alpha.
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

struct Smoke {
    lit: vec4<f32>,
    shade: vec4<f32>,
    /// Towards the sun.
    sun: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> smoke: Smoke;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var noise: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var noise_sampler: sampler;

const DUST = vec3(0.66, 0.52, 0.35);
const SPRAY = vec3(1.75, 1.85, 1.9);

// As `PuffKind` in smoke.rs.
const IS_DUST = 1u;
const IS_SPLASH = 2u;
const IS_FLASH = 3u;
const IS_FLAME = 4u;
const IS_BANK = 5u;
const IS_RING = 6u;
const IS_KICK = 7u;
const IS_CLOUD = 8u;
const IS_SOOT = 9u;
const IS_EMBER = 10u;
const IS_BLAZE = 11u;

/// Fire from white-hot to dark red. Adds light and hides next to nothing.
fn fire(heat: f32, in: VertexOutput) -> vec4<f32> {
    let h = clamp(heat, 0.0, 1.0);
    var seen = 1.0;
@if(DISTANCE_FOG)
    seen = 1.0 - apply_fog(fog, vec4(0.0, 0.0, 0.0, 1.0), in.world_position.xyz, view.world_position, in.position.xy).g / max(fog.base_color.g, 1e-4);
    return vec4(vec3(4.2, 1.5, 0.32) * h * h + vec3(1.6, 0.35, 0.04) * h, 0.35 * h) * seen;
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let p = in.uv * 2.0 - 1.0;
    let r2 = dot(p, p);
    let tag = mesh_functions::get_tag(in.instance_index);
    let age = f32(tag & 0xfffu) / 4095.0;
    let seed = f32((tag >> 12u) & 0xffu) / 256.0;
    let kind = (tag >> 20u) & 15u;
    let soot = kind == IS_SOOT;
    let cloud = kind == IS_CLOUD;
    let dust = kind == IS_DUST || kind == IS_KICK || cloud;
    let bank = kind == IS_BANK || cloud || soot;
    if kind == IS_RING {
        // Two ripples, broken up, on the water.
        let r = sqrt(r2);
        let ripple = smoothstep(0.10, 0.0, abs(r - 0.86)) + 0.6 * smoothstep(0.09, 0.0, abs(r - 0.52));
        let gaps = textureSampleLevel(noise, noise_sampler, p * 0.21 + seed * 5.0, 0.0).a;
        let foam = ripple * smoothstep(0.30, 0.62, gaps) * (1.0 - age) * (1.0 - age) * 0.75;
        var white = mix(smoke.shade.rgb, smoke.lit.rgb, 0.6) * SPRAY;
@if(DISTANCE_FOG)
        white = apply_fog(fog, vec4(white, 1.0), in.world_position.xyz, view.world_position, in.position.xy).rgb;
        return vec4(white * foam, foam);
    }
    if kind == IS_FLAME {
        // Tongues that narrow upwards, licked by rising noise. v runs down.
        let up = 1.0 - in.uv.y;
        let t = globals.time;
        let lick = textureSampleLevel(noise, noise_sampler, vec2(in.uv.x * 0.16 + seed, in.uv.y * 0.13 + t * 0.21 + seed * 3.0), 0.0).a - 0.5;
        let x = p.x + lick * 1.3 * up;
        let width = 0.62 * pow(max(1.0 - up, 0.0), 0.6) * smoothstep(-0.10, 0.14, up);
        return fire(smoothstep(width, width * 0.15, abs(x)) * (1.1 - 0.6 * up) * (0.85 + 0.5 * lick), in);
    }
    if kind == IS_BLAZE {
        // Sheets of fire torn into tongues by noise that rushes upwards.
        let up = 1.0 - in.uv.y;
        let t = globals.time;
        let slow = textureSampleLevel(noise, noise_sampler, vec2(p.x * 0.11 + seed, in.uv.y * 0.16 + t * 0.24 + seed * 3.0), 0.0).a;
        let quick = textureSampleLevel(noise, noise_sampler, vec2(p.x * 0.27 - seed, in.uv.y * 0.27 + t * 0.52 + seed * 7.0), 0.0).a;
        let torn = slow * 0.62 + quick * 0.38 - 0.5;
        let x = p.x + (slow - 0.5) * 0.9 * up;
        let body = 1.0 - x * x * 1.25 - up * 1.05 + torn * (1.6 + 1.8 * up);
        let heat = smoothstep(0.08, 0.85, body) * smoothstep(0.0, 0.10, up) * smoothstep(1.0, 0.80, abs(p.x)) * smoothstep(1.0, 0.85, up);
        return fire(heat * (1.0 - 0.45 * up), in) * vec4(vec3(0.75), 1.0);
    }
    if kind == IS_EMBER {
        // A handful of sparks, each on its own way out.
        var heat = 0.0;
        for (var k = 0u; k < 7u; k++) {
            let way = seed * 40.0 + f32(k) * 2.4;
            let spark = vec2(cos(way), sin(way * 1.7)) * (0.15 + 0.75 * age) * fract(seed * 9.7 + f32(k) * 0.618);
            heat += smoothstep(0.042, 0.0, distance(p, spark)) * (0.6 + 0.4 * sin(globals.time * 19.0 + way));
        }
        return fire(heat * (1.0 - age), in);
    }
    if kind == IS_FLASH {
        let rays = 0.55 + 0.45 * sin(atan2(p.y, p.x) * 5.0 + seed * 40.0);
        return fire((1.0 - smoothstep(0.05, 0.35 + 0.65 * rays, sqrt(r2))) * (1.0 - age) * 1.2, in);
    }

    // Two layers sliding over each other make the smoke churn as it ages.
    let at = p * select(0.17, 0.27, bank) + vec2(seed * 7.13, seed * 3.71);
    let a = textureSample(noise, noise_sampler, at + vec2(age * 0.10, 0.0)).a;
    let b = textureSample(noise, noise_sampler, at * 1.9 - vec2(0.0, age * 0.16)).a;
    let n = a * 0.6 + b * 0.4;

    // Solid in the middle, eaten away by the noise towards the rim and with age.
    var alpha = smoothstep(0.0, 0.6, (1.0 - r2) * 1.25 - (1.0 - n) * (select(0.95, 1.45, bank) + 0.3 * age));
    if bank {
        // Thin and ragged: it gathers slowly and is long in going.
        alpha *= smoothstep(0.0, select(0.14, 0.05, soot || cloud), age) * (1.0 - smoothstep(0.35, 1.0, age)) * select(select(0.62, 0.30, cloud), 0.80, soot);
    } else {
        alpha *= smoothstep(0.0, 0.03, age) * (1.0 - age) * (1.0 - age) * select(0.88, 0.34, dust);
    }
    if kind == IS_SPLASH {
        // Droplets rather than a cloud.
        // They fly outwards and up in a crown, then fall.
        let q = vec2(p.x, p.y + 0.35 * age);
        let drops = textureSampleLevel(noise, noise_sampler, q * mix(2.0, 1.3, age) + seed * 5.0, 0.0).r;
        let crown = (1.0 - smoothstep(0.35, 0.98, sqrt(r2))) * (1.0 - smoothstep(0.15, 0.8, p.y));
        alpha = smoothstep(0.58, 0.72, drops + 0.16 * crown) * sqrt(crown) * (1.0 - age * age) * 0.95;
    }

    // Fade out where the square cuts into the ground or men, and near the camera.
    let depth = -depth_ndc_to_view_z(in.position.z);
@if(DEPTH_PREPASS) {
    let behind = -depth_ndc_to_view_z(prepass_depth(in.position, 0u));
    alpha *= saturate((behind - depth) / 1.2);
}
    // Dust more so: a veil over the whole picture hides the men behind it.
    alpha *= saturate((depth - 1.5) / select(6.0, 22.0, dust));

    // Light it as a lumpy ball.
    let back = normalize(in.world_normal);
    let right = normalize(cross(vec3(0.0, 1.0, 0.0), back));
    let up = cross(back, right);
    let normal = right * p.x - up * p.y + back * sqrt(max(1.0 - r2, 0.0));
    var light = saturate(dot(normal, smoke.sun.xyz) * 0.4 + 0.5 + (n - 0.5) * 0.7);
    if kind == IS_SPLASH {
        light = 1.0;
    }
    var color = mix(smoke.shade.rgb, smoke.lit.rgb, light) * select(select(vec3(1.0), SPRAY, kind == IS_SPLASH), DUST, dust);
    if soot {
        // Black over the flames, greyer the further it has drifted.
        color *= mix(vec3(0.055, 0.050, 0.048), vec3(0.26, 0.26, 0.27), smoothstep(0.0, 0.8, age));
        color += vec3(0.55, 0.16, 0.03) * smoothstep(0.10, 0.0, age);
    }
@if(DISTANCE_FOG)
    color = apply_fog(fog, vec4(color, 1.0), in.world_position.xyz, view.world_position, in.position.xy).rgb;
    return vec4(color * alpha, alpha);
}
