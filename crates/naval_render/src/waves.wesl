// The swell, as in waves.rs: the shader and the ships must agree on it.
const COUNT = 7;
/// How sharp crests are, and how flat troughs: 0 for plain sines, below 1.
const SHARP = 0.55;

struct Waves {
    /// Wave vector in x and z, height in metres, radians a second.
    parts: array<vec4<f32>, COUNT>,
}

/// Height of the surface, and its slope in x and z.
fn swell(waves: Waves, p: vec2<f32>, depth: f32, time: f32) -> vec3<f32> {
    var sum = vec3(0.0);
    for (var i = 0; i < COUNT; i++) {
        let w = waves.parts[i];
        let at = dot(w.xy, p) - w.w * time;
        // Water circles as a wave goes by, which crowds it together in crests:
        // there the phase runs faster. So a place has one height, unlike when
        // the water itself is moved. The last term keeps the sea level.
        let turn = vec2(cos(at), sin(at));
        // Sine and cosine of `at - ahead`; `ahead` is small enough for a series,
        // which costs much less than asking for them again.
        let ahead = SHARP * turn.x;
        let e = ahead * ahead;
        let little = vec2(1.0 - e * (0.5 - e / 24.0), ahead * (1.0 - e / 6.0));
        let bent = vec2(turn.x * little.x + turn.y * little.y, turn.y * little.x - turn.x * little.y);
        sum += vec3(bent.y + SHARP * 0.48, w.xy * bent.x * (1.0 + SHARP * turn.y)) * w.z;
    }
    return sum * smoothstep(0.0, 6.0, depth);
}
