// Enlarges the 3D view to the size of the window. See resolution.rs.

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var picture: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var smooth_sampler: sampler;

struct Varying {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn vertex(@location(0) corner: vec3<f32>) -> Varying {
    var out: Varying;
    out.position = vec4(corner.xy, 0.0, 1.0);
    out.uv = corner.xy * vec2(0.5, -0.5) + 0.5;
    return out;
}

// Of the sharpening. 0.5 is a Catmull-Rom spline.
const SHARP = 0.72;

/// A bicubic filter, which keeps edges crisp where the graphics card's own
/// would smear them. Pairs of texels are read at once by sampling between
/// them, and the four corners, which hardly count, not at all.
@fragment
fn fragment(in: Varying) -> @location(0) vec4<f32> {
    let size = vec2<f32>(textureDimensions(picture));
    let at = in.uv * size;
    let middle = floor(at - 0.5) + 0.5;
    let f = at - middle;
    let g = f * f;
    let h = g * f;
    let w0 = SHARP * (-h + 2.0 * g - f);
    let w1 = (2.0 - SHARP) * h + (SHARP - 3.0) * g + 1.0;
    let w2 = (SHARP - 2.0) * h + (3.0 - 2.0 * SHARP) * g + SHARP * f;
    let w3 = SHARP * (h - g);
    let w12 = w1 + w2;
    let uv0 = (middle - 1.0) / size;
    let uv12 = (middle + w2 / w12) / size;
    let uv3 = (middle + 2.0) / size;

    let center = textureSampleLevel(picture, smooth_sampler, uv12, 0.0).rgb;
    let left = textureSampleLevel(picture, smooth_sampler, vec2(uv0.x, uv12.y), 0.0).rgb;
    let right = textureSampleLevel(picture, smooth_sampler, vec2(uv3.x, uv12.y), 0.0).rgb;
    let above = textureSampleLevel(picture, smooth_sampler, vec2(uv12.x, uv0.y), 0.0).rgb;
    let below = textureSampleLevel(picture, smooth_sampler, vec2(uv12.x, uv3.y), 0.0).rgb;
    let k = vec4(w0.x * w12.y, w3.x * w12.y, w12.x * w0.y, w12.x * w3.y);
    let whole = w12.x * w12.y;
    let color = (center * whole + left * k.x + right * k.y + above * k.z + below * k.w) / (whole + k.x + k.y + k.z + k.w);

    // Sharpening leaves bright and dark seams along strong edges, such as spears
    // against the sky. Nothing may leave the range of what lies around it.
    let low = min(center, min(min(left, right), min(above, below)));
    let high = max(center, max(max(left, right), max(above, below)));
    return vec4(clamp(color, low, high), 1.0);
}
