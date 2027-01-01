// The sea: swell and ripples, the sky in them, shallows, breakers on the shore
// and the foam of ships. See sea.rs for the inputs.
import bevy_pbr::render::{mesh_functions, view_transformations::position_world_to_clip};

@if(PREPASS_PIPELINE)
import bevy_pbr::prepass::io::{Vertex, VertexOutput, decompress_vertex};
@if(PREPASS_PIPELINE)
import bevy_render::globals::Globals;
@else
import bevy_pbr::render::{
    forward_io::{FragmentOutput, Vertex, VertexOutput, decompress_vertex},
    mesh_types::MESH_FLAGS_SHADOW_RECEIVER_BIT,
    mesh_view_bindings::{globals, lights as sky_lights, view},
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
};
import package::surf::surf;
import package::waves::{Waves, swell, swell_far};

@if(PREPASS_PIPELINE)
@group(0) @binding(1) var<uniform> globals: Globals;

struct Sea {
    waves: Waves,
    /// The sky at the horizon and overhead; the first w is 1 if ships are
    /// mirrored, too.
    skies: array<vec4<f32>, 2>,
    /// Where the wind blows, how hard, and how hard it rains.
    weather: vec4<f32>,
    /// Corner and size of the chart.
    chart: vec4<f32>,
    /// x: how the tide runs, y: whether clouds hide the sun, z: number of lights,
    /// w: height of the waves.
    tide: vec4<f32>,
    /// Waves that reach land: seconds a metre in x and z over deep water, seconds
    /// from one to the next, and their height.
    surf: vec4<f32>,
    /// Fires and lanterns: where, and how bright.
    lights: array<vec4<f32>, 16>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> sea: Sea;
@if(!PREPASS_PIPELINE)
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var noise: texture_2d<f32>;
@if(!PREPASS_PIPELINE)
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var noise_sampler: sampler;
/// Depth, and the current at flood.
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var chart: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(104) var chart_sampler: sampler;
@if(!PREPASS_PIPELINE)
@group(constants::MATERIAL_BIND_GROUP) @binding(105) var foam_map: texture_2d<f32>;
/// Ships and fires, seen from below the water; see mirror.rs.
@if(!PREPASS_PIPELINE)
@group(constants::MATERIAL_BIND_GROUP) @binding(106) var mirror: texture_2d<f32>;

/// How much later than over deep water waves get to a place, how much of them is left,
/// and the gradient of their arrival.
@group(constants::MATERIAL_BIND_GROUP) @binding(107) var surf_map: texture_2d<f32>;

/// Depth again, finer.
@group(constants::MATERIAL_BIND_GROUP) @binding(108) var shore: texture_2d<f32>;

/// The first texel of `shore` lies so much further in than that of the chart,
/// whose texels are larger. As in sea.rs.
const SHORE_INSET = 3.0;

// As in foam.rs.
const FOAM_SPAN = 819.2;
const FOAM_LEVEL = 128.0 / 255.0;
const FOAM_STEEPEST = 0.8 * 255.0 / 127.0;

// As in whitecaps.rs.
const CAPS_SEEN = 350.0;
const CAPS_CLEAR = 230.0;

const FOAM_WHITE = vec3(0.70, 0.74, 0.74);
/// How bright foam is in the shade, against the sky.
const FOAM_SKYLIGHT = 0.7;

fn chart_at(p: vec2<f32>) -> vec4<f32> {
    return textureSampleLevel(chart, chart_sampler, (p - sea.chart.xy) / sea.chart.zw, 0.0);
}

/// The finer depth where it matters, at the edge of the sea; else `coarse`.
fn depth_at(p: vec2<f32>, coarse: f32) -> f32 {
    if coarse > 3.5 || coarse < -3.5 {
        return coarse;
    }
    return textureSampleLevel(shore, chart_sampler, (p - sea.chart.xy - SHORE_INSET) / (sea.chart.zw - 2.0 * SHORE_INSET), 0.0).r;
}

/// Waves beyond this many metres of water are the open sea's alone.
const SURF_DEPTH = 9.0;

/// The surf at a place: height, slope in x and z, and its foam.
fn surf_at(p: vec2<f32>, depth: f32) -> vec4<f32> {
    let there = textureSampleLevel(surf_map, chart_sampler, (p - sea.chart.xy) / sea.chart.zw, 0.0);
    let since = globals.time - dot(p, sea.surf.xy) - there.x;
    return surf(p, depth, since, sea.surf.z, sea.surf.w * there.y, there.zw);
}

/// 1 where the water may mirror a fire or lantern, 0 where it can't: asked at
/// every vertex, as most of the sea is far from any such streak and asking at
/// every pixel is slow. `slack`: metres to err on the safe side.
@if(!PREPASS_PIPELINE)
fn near_streak(p: vec3<f32>, slack: f32) -> f32 {
    let eye = view.world_position.xyz;
    for (var i = 0; i < i32(sea.tide.z); i++) {
        let light = sea.lights[i].xyz;
        let line = eye.xz - light.xz;
        let off = p.xz - light.xz;
        let long = max(length(line), 1.0);
        let ahead = dot(off, line) / long;
        let aside = abs(off.x * line.y - off.y * line.x) / long;
        // A calm sea shows it in one place, waves some way before and behind.
        let place = long * light.y / max(light.y + eye.y, 0.1);
        if ahead > -slack && ahead < place * 2.5 + 8.0 + slack && aside < 3.0 + 0.22 * length(off) + slack {
            return 1.0;
        }
    }
    return 0.0;
}

@vertex
fn vertex(packed: Vertex) -> VertexOutput {
    let i = packed.instance_index;
    let v = decompress_vertex(packed, i);
    var p = mesh_functions::mesh_position_local_to_world(mesh_functions::get_world_from_local(i), vec4(v.position, 1.0));
    // Where the vertices lie too far apart for waves, only the light shows them.
    let off = max(abs(v.position.x), abs(v.position.z));
    let depth = depth_at(p.xz, chart_at(p.xz).x);
    var height = swell_far(sea.waves, p.xz, depth, globals.time, off);
    if depth < SURF_DEPTH {
        height += surf_at(p.xz, depth).x * smoothstep(900.0, 300.0, off);
    }
    p.y = height;
    var out: VertexOutput;
    out.world_position = p;
    out.position = position_world_to_clip(p.xyz);
@if(PREPASS_PIPELINE) {
    // The two passes round differently. If this one came out nearer to the eye,
    // it would leave holes in the other.
    out.position.z *= 0.99995;
}
@if(PREPASS_PIPELINE && UNCLIPPED_DEPTH_ORTHO_EMULATION) {
    out.unclipped_depth = out.position.z;
    out.position.z = min(out.position.z, 1.0);
}
@if(!PREPASS_PIPELINE || NORMAL_PREPASS_OR_DEFERRED_PREPASS)
    out.world_normal = vec3(0.0, 1.0, 0.0);
@if(VERTEX_UVS_A)
    out.uv = v.uv;
@if(VERTEX_UVS_A && !PREPASS_PIPELINE)
    out.uv.x = near_streak(p.xyz, 2.0 + 0.04 * length(v.position.xz));
@if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = i;
    return out;
}

/// Slope of the ripples in x and z, and their height in z. Two copies that
/// start over in turn, so that a drift that changes from place to place never
/// stretches the pattern.
@if(!PREPASS_PIPELINE)
fn ripples(p: vec2<f32>, drift: vec2<f32>, size: f32) -> vec3<f32> {
    const TURN = 7.0;
    let t = globals.time / TURN;
    let a = fract(t);
    let b = fract(t + 0.5);
    let na = textureSample(noise, noise_sampler, (p - drift * a * TURN) / size).rgb;
    let nb = textureSample(noise, noise_sampler, (p - drift * b * TURN) / size + 0.37).rgb;
    let n = mix(na, nb, abs(a * 2.0 - 1.0));
    return vec3(n.gb - 0.5, n.r);
}

/// Smooth noise as wide as `size` metres that the wind carries at `speed`.
/// `turn` is the cosine and sine of an angle: fields that lie askew to each
/// other never repeat together.
@if(!PREPASS_PIPELINE)
fn field(p: vec2<f32>, turn: vec2<f32>, size: f32, speed: f32) -> f32 {
    let at = p - sea.weather.xy * speed * globals.time;
    return textureSample(noise, noise_sampler, vec2(at.x * turn.x - at.y * turn.y, at.x * turn.y + at.y * turn.x) / size).a;
}

/// Smooth noise that stays where it is.
@if(!PREPASS_PIPELINE)
fn field_still(p: vec2<f32>, size: f32) -> f32 {
    return textureSample(noise, noise_sampler, p / size).a;
}

/// Metres of water that hide the bottom.
const SEEN_DEPTH = 12.0;

/// How much of the bottom's light comes up through so much water.
@if(!PREPASS_PIPELINE)
fn through_water(depth: f32) -> vec3<f32> {
    return exp(-max(depth, 0.0) * vec3(0.72, 0.25, 0.25)) * smoothstep(SEEN_DEPTH, 1.0, depth);
}

/// The bottom at a place: sand, and dark weed and rock. `wide` and `high` are
/// how far the place moves from one pixel to the next.
@if(!PREPASS_PIPELINE)
fn bottom(p: vec2<f32>, depth: f32, wide: vec2<f32>, high: vec2<f32>, near: f32) -> vec3<f32> {
    let bed = textureSampleGrad(noise, noise_sampler, p / 23.0, wide / 23.0, high / 23.0).a;
    let growth = textureSampleGrad(noise, noise_sampler, p / 71.0 + 0.4, wide / 71.0, high / 71.0).a;
    let weed = smoothstep(0.46, 0.62, growth * 0.7 + bed * 0.3) * smoothstep(0.5, 1.5, depth);
    let ground = mix(vec3(0.33, 0.28, 0.19) * (0.70 + 0.6 * bed), vec3(0.045, 0.060, 0.030), weed * 0.85);
    // Sunlight that the waves gather into a net.
    let t = globals.time;
    let one = textureSampleGrad(noise, noise_sampler, p / 9.0 + t * vec2(0.016, 0.011), wide / 9.0, high / 9.0).r;
    let other = textureSampleGrad(noise, noise_sampler, p / 7.3 - t * vec2(0.013, 0.017), wide / 7.3, high / 7.3).r;
    let net = smoothstep(0.16, 0.0, abs(one - other)) * near * (1.0 - sea.tide.y) * smoothstep(0.2, 1.0, depth);
    // Even a little water over it takes the red out.
    return ground * mix(vec3(1.0), vec3(0.50, 0.84, 0.86), smoothstep(0.0, 0.9, depth)) * (1.0 + 0.8 * net);
}

/// What the surface mirrors: the sky with its clouds.
@if(!PREPASS_PIPELINE)
fn mirrored(dir: vec3<f32>) -> vec3<f32> {
    let up = max(dir.y, 0.0);
    let sky = mix(sea.skies[0].rgb, sea.skies[1].rgb, sqrt(up));
    let clouds = textureSampleLevel(noise, noise_sampler, dir.xz / (up + 0.15) * 0.10 + globals.time * 0.0006, 1.0).a;
    return sky * (0.86 + 0.32 * clouds);
}

/// Metres from the water to what it usually mirrors: so far waves throw the
/// picture off.
const MIRRORED_AT = 6.0;
/// Looking down as steeply as this, no ships are mirrored. As in mirror.rs.
const STEEP = 0.8;

/// The same for land, which is further off.
const LAND_AT = 45.0;
/// Ships hide what is behind them in the mirror, land only so much of it, for
/// waves far apart mirror other parts of the sky. As in coast.wesl.
const LAND_HIDES = 0.6;

/// The mirror `away` metres from `p`, where the sight goes `back` from.
@if(!PREPASS_PIPELINE)
fn mirror_at(p: vec3<f32>, back: vec3<f32>, to_eye: vec3<f32>, away: f32) -> vec4<f32> {
    // A wave that tilts away far enough to mirror what is below the horizon
    // mirrors another wave, and that one the ship.
    let there = p + vec3(back.x, max(back.y, 0.5 * to_eye.y), back.z) * away;
    // The mirror's camera sees a place where the view would see its mirror
    // image, but upside down.
    let at = position_world_to_clip(there * vec3(1.0, -1.0, 1.0));
    let uv = at.xy / at.w * 0.5 + 0.5;
    let edge = 0.5 / vec2<f32>(textureDimensions(mirror));
    return textureSampleLevel(mirror, noise_sampler, clamp(uv, edge, 1.0 - edge), 0.0);
}

/// Ships and land in the mirror, premultiplied.
@if(!PREPASS_PIPELINE)
fn mirrored_things(p: vec3<f32>, back: vec3<f32>, to_eye: vec3<f32>) -> vec4<f32> {
    let near = mirror_at(p, back, to_eye, MIRRORED_AT);
    let far = mirror_at(p, back, to_eye, LAND_AT);
    // So far off, no ship may show.
    let land = select(far, near, far.a > LAND_HIDES + 0.02);
    return mix(land, near, smoothstep(LAND_HIDES, 0.95, near.a)) * smoothstep(STEEP, STEEP - 0.2, to_eye.y);
}

@if(!PREPASS_PIPELINE)
@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    let p = in.world_position.xz;
    let eye = view.world_position.xyz;
    let texel = fwidth(p.x) + fwidth(p.y);
    var here = chart_at(p);
    here.x = depth_at(p, here.x);
    let blow = sea.weather.xy;
    let hard = clamp(sea.weather.z, 0.0, 1.2);
    let current = here.yz * sea.tide.x;
    let running = length(current);

    var wave = swell(sea.waves, p, here.x, globals.time);
    var surge = vec4(0.0);
    if here.x < SURF_DEPTH {
        surge = surf_at(p, here.x);
        wave += surge.xyz;
    }
    let depth = here.x + wave.x;

    // ---- Gusts, dark where they ruffle the water, and slicks between them.
    let gusts = field(p, vec2(0.92, 0.39), 330.0, 5.0) * 0.6 + field(p, vec2(0.45, -0.89), 143.0, 6.5) * 0.4;
    let gust = smoothstep(0.33, 0.70, gusts);
    let patches = clamp((field(p, vec2(0.80, 0.60), 61.0, 1.4) + field(p, vec2(-0.28, 0.96), 97.0, 1.1) - 1.0) * 0.75 + 0.5, 0.0, 1.0);

    // ---- The shape of the surface.
    let across = vec2(-blow.y, blow.x);
    // Ripples lie across the wind: drawn out sideways.
    let q = vec2(dot(p, blow), dot(p, across) * 0.55);
    let drift = vec2(1.1 + 1.3 * hard, 0.15) + vec2(dot(current, blow), dot(current, across));
    let near = 1.0 - smoothstep(0.06, 0.7, texel);
    let middle = 1.0 - smoothstep(0.4, 4.0, texel);
    let small = ripples(q, drift, 3.4);
    let large = ripples(q.yx + 31.0, drift.yx * 1.3, 13.0);
    let broad = ripples(q + 11.0, drift * 1.6, 47.0);
    let ruffled = mix(0.50, 1.40, gust);
    let r = (small.xy * (0.22 + 0.30 * hard) * near + large.yx * (0.26 + 0.34 * hard) * middle) * ruffled + broad.xy * (0.16 + 0.22 * hard);
    // Waves come in groups. From far above, all their even rows would show.
    let rows = mix(1.0, 0.55, smoothstep(0.4, 2.5, texel));
    var slope = wave.yz * mix(0.60, 1.30, patches) * rows + blow * r.x + across * r.y;
    // Races where the tide runs hard, and rings of rain.
    let race = smoothstep(0.5, 1.5, running);
    slope += race * (ripples(p, current * 1.5, 7.0).xy) * 0.55 * middle;
    let drops = textureSample(noise, noise_sampler, p / 0.9 + fract(globals.time * vec2(3.1, 5.7))).gb - 0.5;
    slope += sea.weather.w * drops * 0.5 * near;

    // ---- Foam: white horses, breakers, and what ships leave.
    let lace = small.z * 0.55 + large.z * 0.45;
    // Crests break where the wind is hardest. What breaks runs with the waves,
    // through a pattern that doesn't: so each is born, and dies.
    let first = sea.waves.parts[0];
    let runs = normalize(first.xy);
    let ahead = dot(p, runs) - first.w / length(first.xy) * globals.time;
    let beside = dot(p, vec2(-runs.y, runs.x));
    let height = wave.x / sea.tide.w;
    // Short lines along the crests, a few metres long, gathered in flocks.
    let born = textureSample(noise, noise_sampler, vec2(ahead / 27.0, beside / 118.0)).r;
    let dies = field(p, vec2(0.62, -0.78), 53.0, 1.0);
    let breaks = height * 0.22 + (born - 0.5) * 0.95 + (dies - 0.5) * 0.55 + (gust - 0.5) * 0.30 + hard * 0.42 + (sea.tide.w - 1.1) * 0.22;
    // Sharp in front, and torn threads left behind.
    let back_side = smoothstep(-0.03, 0.05, dot(wave.yz, runs));
    let torn = (small.z - 0.5) * near + (large.z - 0.5) * 0.4;
    let horses = smoothstep(0.62, 0.98, breaks + torn * mix(0.45, 0.9, back_side)) * mix(1.0, 0.45 + 1.1 * small.z, near) * (1.0 - 0.5 * back_side) * smoothstep(0.15, 0.45, hard);
    // Long lines that wind and current comb out of old foam, here and there.
    let combed = select(blow, current / max(running, 1e-3), running > 0.35);
    let side = dot(p, vec2(-combed.y, combed.x));
    let along = dot(p, combed);
    let bent = side + 5.0 * (patches - 0.5) + 2.5 * sin(along / 37.0);
    let threads = textureSample(noise, noise_sampler, vec2(along / 210.0 - globals.time * 0.004, bent / 31.0)).a
        * textureSample(noise, noise_sampler, vec2(along / 97.0 + 0.3, bent / 13.3 + 0.7)).r;
    let streaks = smoothstep(0.34, 0.52, threads) * smoothstep(0.45, 0.80, patches) * smoothstep(0.35, 0.6, lace) * (0.02 + 0.14 * hard + 0.36 * race) * middle;
    // Breakers: white and whole where they fall over, then ever more torn. Where
    // the water ends on the sand, its edge.
    let edge = smoothstep(0.16, 0.02, depth) * smoothstep(-0.6, 0.2, here.x + 0.5);
    let breaker = clamp(smoothstep(0.42, 0.86, surge.w + (lace - 0.5) * 1.5 + (small.z - 0.5) * 0.4 * near) + edge * smoothstep(0.32, 0.56, lace) * 0.8, 0.0, 1.0);
    // Near the camera real crests break, see whitecaps.rs.
    let near_ships = textureSampleLevel(foam_map, noise_sampler, p / FOAM_SPAN, 0.0);
    let churned = near_ships.r;
    // Only the stretch around the camera is up to date; as in foam.rs.
    let middle_of_map = eye.xz - view.world_from_view[2].xz * 200.0;
    let off = abs(p - middle_of_map) / (FOAM_SPAN * 0.5);
    let known = 1.0 - smoothstep(0.80, 0.97, max(off.x, off.y));
    // No water inside open boats, whatever the waves do.
    if known > 0.5 && near_ships.g > 0.5 {
        discard;
    }
    // Water laps at every hull, under way or not: a broken white line that
    // comes and goes with the waves.
    let hug = known * clamp(near_ships.g * 4.0, 0.0, 1.0);
    let swash = 0.10 * sin(globals.time * 1.5 + dot(p, vec2(0.33, 0.27)));
    let lap = smoothstep(0.74, 1.04, hug + (lace - 0.5) * 1.2 + swash) * smoothstep(0.35, 0.7, hug);
    // Torn all over, and into holes where it is old.
    let wake = known * smoothstep(0.62, 1.05, churned * 1.05 + (lace * 0.7 + (small.z - 0.5) * 0.35 * near) - 0.05) * smoothstep(0.02, 0.2, churned);
    let froth = known * churned * (0.10 + 0.22 * smoothstep(0.35, 0.7, lace));
    let foam = clamp(horses * 0.7 * (1.0 - 0.75 * known * smoothstep(CAPS_SEEN, CAPS_CLEAR, distance(eye, in.world_position.xyz))) + streaks + breaker * 0.85 + wake * 0.9 + froth + lap * 0.62, 0.0, 1.0);
    // Thick foam is a heap of bubbles, with hollows that are less white.
    let heaped = FOAM_WHITE * mix(1.0, 0.62 + 0.38 * smoothstep(0.30, 0.66, small.z * 0.6 + large.z * 0.4), near * 0.5 + middle * 0.5);
    // Under foam the ripples are gone, and a wake smooths them out for long.
    slope *= 1.0 - 0.55 * clamp(wake + breaker + known * churned * 1.2, 0.0, 1.0);
    // The waves that ships send out. From far off they are too fine to draw.
    slope += (near_ships.ba - FOAM_LEVEL) * FOAM_STEEPEST * known * (1.0 - smoothstep(0.8, 5.0, texel));

    // ---- Soot that drifts on it, combed into lines and torn by the ripples. Kept
    // short: more of it cost 0.5 ms a frame.
    let soot = smoothstep(0.02, 0.60, here.w * (0.45 + 1.1 * smoothstep(0.10, 0.45, threads * 0.6 + lace * 0.4)));

    // ---- Its colour: deep blue green, and over shallows the bottom.
    let sun_side = 0.5 + 0.5 * dot(normalize(vec3(slope.x, 1.0, slope.y)).xz, blow);
    let lifted = clamp(0.30 + height * 0.9 + sun_side * 0.2, 0.0, 1.0);
    let open = mix(vec3(0.0060, 0.027, 0.040), vec3(0.011, 0.056, 0.064), lifted) * mix(1.25, 0.72, gust);
    // Most of the sea is too deep to see the bottom, and looking is slow.
    let wide = dpdx(p);
    let high = dpdy(p);
    // Bars and gullies that the relief is too coarse for. Where ships could run
    // aground they are slight: what looks shallow is, and what looks deep too.
    let bars = field_still(p, 37.0) * 0.6 + field_still(p.yx + 50.0, 83.0) * 0.4 - 0.5;
    let uneven = depth + bars * mix(2.4 * min(depth, 1.3), 12.0, smoothstep(2.4, 6.0, depth)) * smoothstep(14.0, 8.0, depth);
    let bed = max(uneven, min(depth, 2.8) * mix(0.45, 1.0, smoothstep(1.6, 2.8, depth)));
    // Greener where it gets shallow, before the bottom shows.
    let deep = mix(open, vec3(0.012, 0.074, 0.080), 0.75 * smoothstep(12.5, 3.0, bed));
    var color = deep;
    if bed < SEEN_DEPTH {
        // The waves above it shift what is seen.
        let below = p - slope * clamp(depth, 0.0, 6.0) * 0.8;
        color = mix(deep, bottom(below, bed, wide, high, near), through_water(bed));
    }
    color += vec3(0.02, 0.07, 0.06) * froth;
    let away = eye - in.world_position.xyz;
    let far = length(away);
    let to_eye = away / far;
    // Light that falls through a crest from behind, towards the eye.
    let sun = sky_lights.directional_lights[0].direction_to_light;
    let against = clamp(-dot(normalize(to_eye.xz), normalize(sun.xz + 1e-4)), 0.0, 1.0);
    let thin = smoothstep(0.10, 0.75, height) * smoothstep(0.0, 0.30, dot(slope, -to_eye.xz) + 0.10);
    color += vec3(0.010, 0.115, 0.085) * thin * (0.20 + 0.65 * (1.0 - sea.tide.y) * against * against);
    color = mix(color, vec3(0.011, 0.010, 0.009), 0.82 * soot);
    // Her side keeps the sky from the water next to it.
    let shaded = hug * hug;

    var pbr = pbr_input_from_standard_material(in, is_front);
    pbr.N = normalize(vec3(-slope.x, 1.0, -slope.y));
    pbr.material.base_color = vec4(mix(color * (1.0 - 0.6 * shaded), heaped, foam), 1.0);
    // What is too small to see still scatters the light.
    let blur = mix(0.36, 0.13, near) + 0.10 * hard + 0.07 * (gust - 0.5) + 0.42 * sea.tide.y;
    pbr.material.perceptual_roughness = mix(blur, 0.85, foam);
    // Foam gets its skylight below.
    pbr.diffuse_occlusion *= 0.65 * (1.0 - foam);
    // Ripples lift and lower the water into the shadows of ships, which frays
    // their edges, the more the lower the sun. Not at the hull that casts them.
    let low = clamp(0.2 / max(sky_lights.directional_lights[0].direction_to_light.y, 0.05), 0.0, 1.0);
    let fray = (small.xy * near + large.yx * 4.0 * middle) * low * (1.0 - shaded);
    pbr.world_position += vec4(fray.x, 0.0, fray.y, 0.0);
    // Clouds light the sea from all over: a shadow with an edge would lie on the
    // waves like a dark wedge. That `shaded` is all there is then.
    if sea.tide.y > 0.5 {
        pbr.flags &= ~MESH_FLAGS_SHADOW_RECEIVER_BIT;
    }
    // Its reflections come from `mirrored`.
    pbr.specular_occlusion = 0.0;
    var out: FragmentOutput;
    let lit = apply_pbr_lighting(pbr);
    // Waves too far to see turn their near sides to the eye: the mirror never
    // gets as full as that of a flat sea.
    let tilt = 0.04 + 0.10 * hard + 0.09 * gust * (0.5 + hard) + 0.06 * smoothstep(200.0, 2000.0, far);
    // The front of a breaker is rough and full of sand: it mirrors no more than
    // the water around it, or it would be a bright line.
    let even = slope - surge.yz * 0.85;
    let mirror = 0.02 + 0.98 * pow(1.0 - max(dot(normalize(vec3(-even.x, 1.0, -even.y)), to_eye), tilt), 5.0);
    let back = reflect(-to_eye, normalize(mix(vec3(0.0, 1.0, 0.0), pbr.N, 0.6)));
    // Where water ends on the sand there is hardly any to mirror the sky.
    let shine = clamp(mirror * 1.1, 0.0, 0.85) * (1.0 - foam) * mix(0.3, 1.0, smoothstep(0.0, 0.25, depth));
    var above = mirrored(back) * (1.0 - 0.75 * shaded);
    if sea.skies[0].w > 0.0 {
        let things = mirrored_things(in.world_position.xyz, back, to_eye);
        above = above * (1.0 - things.a) + things.rgb;
    }
    var seen = mix(lit.rgb, above, shine);
    // White foam shows the colour of the light: it must be that of the sky which
    // the water around it mirrors. At dusk the atmosphere's own is far bluer.
    seen += heaped * foam * FOAM_SKYLIGHT * mix(sea.skies[0].rgb, sea.skies[1].rgb, 0.6);
    // Fires and lanterns draw streaks on the waves.
    let lights = select(0, i32(sea.tide.z), in.uv.x > 0.0);
    for (var i = 0; i < lights; i++) {
        let light = sea.lights[i];
        let way = light.xyz - in.world_position.xyz;
        let reach = max(dot(way, back), 0.0);
        // Waves draw it out towards the eye.
        let miss = (way - back * reach) * vec3(1.0, 0.55, 1.0);
        let wide = 0.9 + 0.045 * reach;
        seen += vec3(2.6, 0.95, 0.24) * light.w * exp(-dot(miss, miss) / (wide * wide)) * (0.05 + 0.6 * shine) * (0.55 + 0.9 * lace) * (1.0 - foam);
    }
    out.color = main_pass_post_lighting_processing(pbr, vec4(seen, 1.0));
    return out;
}
