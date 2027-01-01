// The surf: waves that get steeper as the water gets shallower, break, and run
// up the beach. surf.rs says when they arrive.

/// Metres of water in which a wave as high as 1 m falls over.
const BREAKS_IN = 2.2;

/// Crests are never quite as even as the bottom: seconds that one is late.
fn late(p: vec2<f32>) -> f32 {
    return 0.75 * sin(p.x / 19.0 + 1.7 * sin(p.y / 23.0)) + 0.45 * sin(p.y / 9.1 - p.x / 11.3) + 0.12 * sin(p.x / 2.9 + p.y / 3.7);
}

/// No wave is as high as the next, nor the same all along its crest.
fn size_of(one: f32, p: vec2<f32>, height: f32) -> f32 {
    return height * (0.74 + 0.30 * sin(one * 2.4 + p.x / 27.0 + p.y / 41.0) + 0.24 * sin(one * 5.1 - p.x / 15.0 + p.y / 12.0));
}

/// How much of a broken wave runs up the sand, and how much of each passes
/// before its highest point, in shallow water.
const RUNS_UP = 0.55;
const FRONT = 0.13;

/// Waves beyond this many metres of water are the open sea's alone.
const SURF_DEPTH = 9.0;

/// The first texel of the finer depths lies so much further in than that of the
/// chart, whose texels are larger. As in sea.rs.
const SHORE_INSET = 3.0;

/// The finer depth at a place. `chart`: corner and size of the chart.
fn shore_at(shore: texture_2d<f32>, linear: sampler, chart: vec4<f32>, p: vec2<f32>) -> f32 {
    return textureSampleLevel(shore, linear, (p - chart.xy - SHORE_INSET) / (chart.zw - 2.0 * SHORE_INSET), 0.0).r;
}

/// As `surf`, at a place on the chart. `waves`: those that reach land, as in
/// sea.wesl.
fn surf_on(surf_map: texture_2d<f32>, linear: sampler, chart: vec4<f32>, waves: vec4<f32>, p: vec2<f32>, depth: f32, time: f32) -> vec4<f32> {
    let there = textureSampleLevel(surf_map, linear, (p - chart.xy) / chart.zw, 0.0);
    let since = time - dot(p, waves.xy) - there.x;
    return surf(p, depth, since, waves.z, waves.w * there.y, there.zw);
}

/// Seconds since the last wave left a place on the beach `high` metres above
/// still water; many if none of the latest got there. The rest as for `surf`.
fn since_washed(p: vec2<f32>, high: f32, since: f32, period: f32, height: f32) -> f32 {
    let turn = (since + late(p)) / period;
    let one = floor(turn);
    for (var k = 0; k < 3; k++) {
        let s = turn - one + f32(k);
        // The share of the wave's height that it takes to get there.
        let need = (high + 0.24 * height * RUNS_UP) / max(size_of(one - f32(k), p, height) * RUNS_UP, 0.01);
        if need >= 1.0 || (s < FRONT && smoothstep(0.0, FRONT, s) < need) {
            continue;
        }
        let leaves = FRONT + (1.0 - FRONT) * (1.0 - sqrt(max(need, 0.0)));
        return max(s - leaves, 0.0) * period;
    }
    return 100.0;
}

/// Height of the surf at a place, its slope in x and z, and how much foam there
/// is. `since`: seconds since the first wave got there; `way`: gradient of that;
/// `height`: that of the waves before they break.
fn surf(p: vec2<f32>, depth: f32, since: f32, period: f32, height: f32, way: vec2<f32>) -> vec4<f32> {
    let turn = (since + late(p)) / period;
    let one = floor(turn);
    let s = turn - one;
    let size = size_of(one, p, height);
    // It rises as it slows down, and once it has broken it is as high as the
    // water lets it be. What is left runs up the sand.
    let shoals = smoothstep(8.5, 2.5, depth);
    let falls = BREAKS_IN * size;
    let after = clamp(depth / max(falls, 0.1), 0.0, 1.0);
    let tall = size * shoals * mix(RUNS_UP, 1.0, after);
    let level = 0.24 * height * shoals * mix(RUNS_UP, 1.0, after);
    // A steep front, and a long back; steeper the shallower it is. The profile
    // is nought at both ends, where the wave before ends and the next begins.
    let front = mix(0.30, FRONT, smoothstep(5.0, 1.0, depth));
    let rise = smoothstep(0.0, front, s);
    let q = (s - front) / (1.0 - front);
    let back = (1.0 - max(q, 0.0)) * (1.0 - max(q, 0.0));
    let up = select(back, rise, s < front);
    let x = s / front;
    let steep = select(-2.0 * (1.0 - q) / (1.0 - front), 6.0 * x * (1.0 - x) / front, s < front);
    // `since` grows as time passes and falls along the way.
    // A front that falls over is steeper than the sheet can be: what shows there
    // is foam.
    let slope = -way * clamp(steep * tall / period, -0.9, 0.9);
    // It breaks where it is too high for the depth: first the crest, then a
    // trail behind it that dies away.
    let broken = smoothstep(1.55, 0.85, depth / max(falls, 0.1)) * smoothstep(0.08, 0.3, size);
    let trail = select(exp(-q * 2.2), smoothstep(0.08, 0.55, x), s < front);
    return vec4(up * tall - level, slope, broken * trail);
}
