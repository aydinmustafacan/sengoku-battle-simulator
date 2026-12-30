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
    /// Towards the sun; w is 1 where snow lies.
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
const IS_PLUME = 12u;
const IS_SPRAY = 13u;
const IS_GUST = 14u;
const IS_CLODS = 15u;

/// White water, as opaque as `alpha`, lit more on the side of the sun.
/// `deep` is where it is thick and shades itself, 0 to 1.
fn water(alpha: f32, side: f32, deep: f32, in: VertexOutput) -> vec4<f32> {
    var a = alpha;
    let depth = -depth_ndc_to_view_z(in.position.z);
@if(DEPTH_PREPASS) {
    a *= saturate((-depth_ndc_to_view_z(prepass_depth(in.position, 0u)) - depth) / 0.5);
}
    a *= saturate((depth - 1.0) / 4.0);
    let right = normalize(cross(vec3(0.0, 1.0, 0.0), normalize(in.world_normal)));
    let light = saturate(0.80 + 0.40 * side * dot(right, smoke.sun.xyz) - 0.55 * deep);
    var color = mix(smoke.shade.rgb, smoke.lit.rgb, light) * SPRAY * 0.86;
@if(DISTANCE_FOG)
    color = apply_fog(fog, vec4(color, 1.0), in.world_position.xyz, view.world_position, in.position.xy).rgb;
    return vec4(color * a, a);
}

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
    let gust = kind == IS_GUST;
    let cloud = kind == IS_CLOUD;
    let dust = kind == IS_DUST || kind == IS_KICK || cloud;
    let bank = kind == IS_BANK || cloud || soot || gust;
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
    if kind == IS_PLUME {
        // Jets that shoot up side by side, some higher than others, and come
        // apart into drops as they fall back.
        let up = 1.0 - in.uv.y;
        let t = age;
        let flight = 4.0 * t * (1.0 - t);
        // The foot spreads into a crown while the middle still rises.
        let lean = p.x / (0.26 + 0.42 * t + 0.25 * up * t);
        let jets = textureSampleLevel(noise, noise_sampler, vec2(lean * 0.16 + seed * 5.0, seed * 3.0), 0.0).r;
        let fine = textureSampleLevel(noise, noise_sampler, vec2(p.x * 0.55 + seed, up * 0.24 - flight * 0.30 + seed * 7.0), 0.0).r;
        let top = flight * (0.42 + 0.62 * jets) * (1.0 - 0.75 * lean * lean);
        let body = (top - up) / 0.30 + (fine - 0.5) * (1.6 + 1.8 * t);
        let crown = (0.22 * sqrt(t) * (1.0 - t) - up) / 0.10 + (0.35 + 0.55 * t - abs(p.x)) * 4.0 - 1.4 + (fine - 0.5) * 2.0;
        let thick = max(smoothstep(0.0, 0.9, body) * smoothstep(1.05, 0.55, abs(lean)), smoothstep(0.0, 1.0, crown) * 0.8);
        // It tears open as it comes down.
        let torn = smoothstep(0.75 * t * t, 0.75 * t * t + 0.35, fine);
        // It rises out of white water, without an edge.
        let foot = smoothstep(0.0, 0.09, up + (fine - 0.5) * 0.10 - 0.10 * p.x * p.x);
        let deep = (1.0 - fine) * (1.0 - up);
        return water(thick * torn * foot * smoothstep(0.0, 0.05, t) * smoothstep(1.0, 0.72, t) * 0.85, clamp(lean, -1.0, 1.0), deep, in);
    }
    if kind == IS_SPRAY {
        // A torn sheet that thins into mist.
        let turn = seed * 6.28;
        let q = vec2(p.x * cos(turn) - p.y * sin(turn), p.x * sin(turn) + p.y * cos(turn));
        let sheet = textureSampleLevel(noise, noise_sampler, q * vec2(0.13, 0.30) + seed * 5.0, 0.0).a;
        let fine = textureSampleLevel(noise, noise_sampler, q * vec2(0.30, 0.55) + seed * 9.0, 0.0).r;
        let body = (1.0 - r2) * 1.1 - (1.0 - sheet * 0.55 - fine * 0.45) * (1.1 + 0.8 * age);
        return water(smoothstep(0.0, 0.45, body) * smoothstep(0.0, 0.08, age) * (1.0 - age) * 0.85, p.x, 0.5 * (1.0 - fine), in);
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
        // Its foot is round, and fades where it meets the deck.
        let foot = smoothstep(0.0, 0.16, up - 0.14 * p.x * p.x);
        var clear = 1.0;
@if(DEPTH_PREPASS) {
        let depth = -depth_ndc_to_view_z(in.position.z);
        clear = saturate((-depth_ndc_to_view_z(prepass_depth(in.position, 0u)) - depth) / 0.7);
}
        return fire(heat * foot * clear * (1.0 - 0.45 * up), in) * vec4(vec3(0.75), 1.0);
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
    if kind == IS_CLODS {
        // Lumps that part from each other as they fly; the square falls with them.
        var lump = 0.0;
        var top = 0.0;
        for (var k = 0u; k < 7u; k++) {
            let own = fract(seed * 9.7 + f32(k) * 0.618);
            let way = seed * 40.0 + f32(k) * 2.4;
            let size = 0.045 + 0.085 * own * own;
            let off = p - vec2(cos(way), sin(way * 1.7)) * (0.10 + 0.72 * sqrt(age)) * (0.35 + 0.65 * fract(own * 7.3));
            // None of them is round, and they tumble.
            let turn = atan2(off.y, off.x) + age * 9.0 * (own - 0.5);
            let edge = size * (0.82 + 0.13 * sin(turn * 2.0 + way) + 0.07 * sin(turn * 5.0 - way));
            let here = smoothstep(edge, edge * 0.72, length(off));
            top = mix(top, 0.5 - 0.5 * off.y / size, here);
            lump = max(lump, here);
        }
        lump *= smoothstep(1.0, 0.85, age) * saturate((-depth_ndc_to_view_z(in.position.z) - 1.0) / 2.0);
        // Earth, some of it with the grass still on.
        let sod = mix(vec3(0.088, 0.055, 0.028), vec3(0.085, 0.105, 0.030), step(0.6, fract(seed * 13.0)) * top);
        // Or snow, but for where it has thawed.
        let stuff = mix(sod, vec3(0.86, 0.90, 0.96), smoke.sun.w * step(0.2, fract(seed * 29.0)));
        var earth = mix(smoke.shade.rgb, smoke.lit.rgb, saturate(0.15 + 0.75 * top)) * stuff;
@if(DISTANCE_FOG)
        earth = apply_fog(fog, vec4(earth, 1.0), in.world_position.xyz, view.world_position, in.position.xy).rgb;
        return vec4(earth * lump, lump);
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
        alpha *= smoothstep(0.0, select(select(0.14, 0.05, soot || cloud), 0.004, gust), age) * (1.0 - smoothstep(0.35, 1.0, age)) * select(select(0.62, 0.30, cloud), 0.80, soot);
        if gust {
            // Thick from the start.
            alpha = min(alpha * 1.6, 0.92) * smoothstep(0.0, 0.012, age);
        }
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
        color += vec3(0.50, 0.15, 0.03) * smoothstep(0.035, 0.0, age);
    }
    if gust {
        // The flash still glows in it, and it is dirtier than a musket's.
        color = color * mix(0.72, 0.95, smoothstep(0.0, 0.3, age)) + vec3(1.6, 0.55, 0.12) * smoothstep(0.018, 0.0, age);
    }
@if(DISTANCE_FOG)
    color = apply_fog(fog, vec4(color, 1.0), in.world_position.xyz, view.world_position, in.position.xy).rgb;
    return vec4(color * alpha, alpha);
}
