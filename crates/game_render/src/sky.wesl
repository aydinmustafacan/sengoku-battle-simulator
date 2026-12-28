// Clouds, stars and the moon, on a triangle over the whole screen. See sky.rs.
import bevy_pbr::render::{
    mesh_view_bindings::{globals, view},
    view_transformations::position_ndc_to_world,
};

struct Sky {
    horizon: vec4<f32>,
    zenith: vec4<f32>,
    lit: vec4<f32>,
    shade: vec4<f32>,
    /// Towards the sun or moon.
    light: vec4<f32>,
    /// Share under clouds, brightness of the stars, whether the atmosphere shows between.
    amounts: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> sky: Sky;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var noise: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var noise_sampler: sampler;

struct Varying {
    @builtin(position) position: vec4<f32>,
    @location(0) at: vec3<f32>,
}

@vertex
fn vertex(@location(0) corner: vec3<f32>) -> Varying {
    var out: Varying;
    // Depth 0 is infinitely far away: everything else stands in front.
    out.position = vec4(corner.xy, 0.0, 1.0);
    // On the near plane positions are linear across the screen.
    out.at = position_ndc_to_world(vec3(corner.xy, 1.0));
    return out;
}

fn hash3(p: vec3<f32>) -> f32 {
    let q = fract(p * vec3(0.1031, 0.1030, 0.0973));
    let r = q + dot(q, q.yzx + 33.33);
    return fract((r.x + r.y) * r.z);
}

fn cloud_noise(p: vec2<f32>) -> f32 {
    let drift = globals.time * vec2(0.0011, 0.0005);
    let a = textureSample(noise, noise_sampler, p * 0.085 + drift).a;
    let b = textureSample(noise, noise_sampler, p.yx * 0.19 - drift * 1.4 + 0.37).a;
    let c = textureSample(noise, noise_sampler, p * 0.16 + drift * 2.0 + 0.71).r;
    return a * 0.50 + b * 0.32 + c * 0.18;
}

/// How dense a heaped cloud is at a place on the sheet, `high` of the way from
/// its flat base to its top. Alpha of the noise gives its body, red its billows.
fn heap(p: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>, high: f32, edge: f32) -> f32 {
    let drift = globals.time * vec2(0.0011, 0.0005);
    let a = textureSampleGrad(noise, noise_sampler, p * 0.062 + drift, dx * 0.062, dy * 0.062).a;
    let b = textureSampleGrad(noise, noise_sampler, p.yx * 0.15 - drift * 1.2 + 0.37, dx.yx * 0.15, dy.yx * 0.15).a;
    let c = textureSampleGrad(noise, noise_sampler, p * 0.21 + drift * 1.6 + 0.71, dx * 0.21, dy * 0.21).r;
    return a * 0.58 + b * 0.42 + (c - 0.5) * (0.10 + 0.10 * high) - edge - 0.16 * high * high;
}

/// Clouds with a dark base and bright tops: a few slices through a layer,
/// nearest first. Colour, multiplied by the alpha beside it.
fn heaps(dir: vec3<f32>, up: f32, glow: f32) -> vec4<f32> {
    const SLICES = 6;
    let sheet = dir.xz / (up + 0.09);
    let dx = dpdx(sheet);
    let dy = dpdy(sheet);
    let edge = 0.78 - 0.50 * sky.amounts.x;
    // The slices start at another height in every pixel, or their edges show.
    let jitter = fract(52.9829189 * fract(dot(dir.xz + dir.y, vec2(711.056, 583.715))));
    var color = vec3(0.0);
    var clear = 1.0;
    for (var k = 0; k < SLICES; k += 1) {
        let high = (f32(k) + 0.8 * jitter) / f32(SLICES);
        let at = sheet * (1.45 + 0.15 * high);
        let much = heap(at, dx * 1.45, dy * 1.45, high, edge);
        if much <= 0.0 {
            continue;
        }
        // The thinner it is on the way to the sun, the brighter.
        let ahead = heap(at + sky.light.xz * 0.16, dx * 1.45, dy * 1.45, high, edge);
        let light = clamp(0.30 + 0.62 * high + (much - ahead) * 3.4 - much * 0.55 + 0.20 * (1.0 - sky.light.y), 0.0, 1.0);
        let dense = min(smoothstep(0.0, 0.085, much) * 0.62, 1.0);
        // A silver lining: thin edges in front of the sun.
        let lining = glow * (1.0 - smoothstep(0.0, 0.09, much));
        color += clear * dense * mix(sky.shade.rgb, sky.lit.rgb, light) * (1.0 + 0.35 * glow + 0.9 * lining);
        clear *= 1.0 - dense;
        if clear < 0.03 {
            break;
        }
    }
    return vec4(color, 1.0 - clear);
}

@fragment
fn fragment(in: Varying) -> @location(0) vec4<f32> {
    let dir = normalize(in.at - view.world_position.xyz);
    let up = max(dir.y, 0.0);
    let overlay = sky.amounts.z;
    let toward = max(dot(dir, sky.light.xyz), 0.0);
    // Far clouds sink into the haze.
    let high = smoothstep(0.0, 0.10, up);
    var cloud: vec3<f32>;
    var alpha: f32;
    if sky.amounts.x > 0.99 {
        // Overcast: one sheet, that crowds together at the horizon, with
        // darker rags of cloud under it.
        let sheet = dir.xz / (up + 0.10) * 1.5;
        let n = cloud_noise(sheet);
        let towards = cloud_noise(sheet + sky.light.xz * 0.22);
        let rags = smoothstep(0.50, 0.72, cloud_noise(sheet.yx * 0.62 + 5.0 + globals.time * 0.0012));
        let light = clamp(0.55 + (n - towards) * 3.2 + (n - 0.5) * 0.9 - 0.35 * rags, 0.0, 1.0);
        cloud = mix(sky.shade.rgb, sky.lit.rgb, light);
        alpha = high;
    } else {
        let seen = heaps(dir, up, pow(toward, 8.0));
        cloud = seen.rgb / max(seen.a, 1e-3);
        alpha = seen.a * high * 0.96;
    }
    if overlay > 0.5 {
        // Low, the sun lights up the air around it.
        let low = 1.0 - smoothstep(0.15, 0.55, sky.light.y);
        let haze = low * (0.30 * pow(toward, 5.0) + 0.35 * pow(toward, 40.0)) * smoothstep(0.35, 0.0, up);
        return vec4(mix(cloud, sky.lit.rgb * 1.25, haze), max(alpha, haze));
    }

    var color = mix(sky.horizon.rgb, sky.zenith.rgb, pow(up, 0.55));
    if sky.amounts.y > 0.0 {
        let cell = dir * 130.0;
        let id = floor(cell);
        let chance = hash3(id);
        if chance > 0.975 {
            let center = vec3(0.3) + 0.4 * vec3(hash3(id + 7.0), hash3(id + 19.0), hash3(id + 31.0));
            let bright = (chance - 0.975) / 0.025;
            let twinkle = 0.8 + 0.2 * sin(globals.time * (1.5 + 3.0 * bright) + chance * 6000.0);
            let size = 0.10 + 0.10 * bright * bright;
            let spot = smoothstep(size, size * 0.3, distance(fract(cell), center));
            color += vec3(0.75, 0.82, 1.0) * spot * (0.22 + 0.9 * bright * bright) * twinkle * smoothstep(0.02, 0.25, up);
        }
        // The moon, with its seas and a halo.
        let side = normalize(cross(vec3(0.0, 1.0, 0.0), sky.light.xyz));
        let disc = vec2(dot(dir, side), dot(dir, cross(sky.light.xyz, side))) / 0.022;
        let r = length(disc);
        let front = step(0.0, dot(dir, sky.light.xyz));
        let seas = textureSampleLevel(noise, noise_sampler, disc * 0.05 + 0.2, 0.0).a;
        color = mix(color, vec3(0.92, 0.90, 0.80) * (0.70 + 0.45 * seas), front * smoothstep(1.0, 0.94, r));
        color += vec3(0.30, 0.36, 0.50) * front * (0.30 * exp(-r * 0.35) + 0.05 * exp(-r * 0.06));
    }
    color = mix(color, cloud, alpha);
    return vec4(color, 1.0);
}
