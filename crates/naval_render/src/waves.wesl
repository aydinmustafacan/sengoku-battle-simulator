// The swell, as in waves.rs: the shader and the ships must agree on it.
const COUNT = 4;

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
        sum += vec3(sin(at), w.xy * cos(at)) * w.z;
    }
    return sum * smoothstep(0.0, 6.0, depth);
}
