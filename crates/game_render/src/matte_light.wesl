// Lighting for ground and grass: Bevy's, but with a cheaper version of the
// sky's light. Bevy's also reflects the sky, which earth and grass are too
// matte to show. See `matte_light` in ground.rs.
import bevy_pbr::render::{
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
    pbr_types::PbrInput,
};

// The sky's diffuse light. Bevy declares these same bindings, but only under
// ENVIRONMENT_MAP, which ground.rs turns off.
@if(MATTE_SKY_LIGHT)
import bevy_pbr::render::mesh_view_bindings::{light_probes, view};
@if(MATTE_SKY_LIGHT)
@group(1) @binding(0) var sky_diffuse: texture_cube<f32>;
@if(MATTE_SKY_LIGHT)
@group(1) @binding(2) var sky_sampler: sampler;

/// The sky's light from a direction, blurred over half of it.
fn sky_light(n: vec3<f32>) -> vec3<f32> {
@if(MATTE_SKY_LIGHT)
    if light_probes.view_cubemap_index >= 0 {
        // Cube maps are left-handed.
        let sky = textureSampleLevel(sky_diffuse, sky_sampler, n * vec3(1.0, 1.0, -1.0), 0.0).rgb;
        return sky * light_probes.intensity_for_view * view.exposure;
    }
    return vec3(0.0);
}

/// How much light a surface in the shade gets for the way it faces: the sky
/// above is brighter than the ground below.
fn shade_from(n: vec3<f32>) -> f32 {
    return mix(0.62, 1.10, n.y * 0.5 + 0.5);
}

fn matte_light(surface: PbrInput) -> vec4<f32> {
    var pbr = surface;
    pbr.diffuse_occlusion *= shade_from(pbr.N);
    var out = apply_pbr_lighting(pbr);
    out = vec4(out.rgb + pbr.material.base_color.rgb * sky_light(pbr.N) * pbr.diffuse_occlusion, out.a);
    return main_pass_post_lighting_processing(pbr, out);
}
