//! Stops Bevy from rebuilding the sky's environment map every frame.
//!
//! The sun never moves during a battle, so one good map lasts for all of it,
//! and rebuilding costs about 1 ms a frame on an M1 Pro.
use bevy::light::{AtmosphereEnvironmentMapLight, EnvironmentMapLight, GeneratedEnvironmentMapLight};
use bevy::pbr::generate::GeneratorBindGroups;
use bevy::prelude::*;
use bevy::render::render_resource::PipelineCache;
use bevy::render::{Render, RenderApp, RenderSystems};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;

/// Consecutive frames drawn with a map being generated and every shader ready.
/// Shared between the main and render worlds.
#[derive(Resource, Clone, Default)]
struct GoodFrames(Arc<AtomicU32>);

/// The map is built from the previous step's textures, so give it a few frames.
const ENOUGH: u32 = 10;

pub struct SkyLightPlugin;

impl Plugin for SkyLightPlugin {
    fn build(&self, app: &mut App) {
        let frames = GoodFrames::default();
        app.insert_resource(frames.clone()).add_systems(Update, freeze);
        if let Some(render) = app.get_sub_app_mut(RenderApp) {
            render.insert_resource(frames).add_systems(Render, count.in_set(RenderSystems::Cleanup));
        }
    }
}

fn count(frames: Res<GoodFrames>, cache: Res<PipelineCache>, generating: Query<(), With<GeneratorBindGroups>>) {
    // Until its shader has compiled, a step is skipped and leaves its map black.
    if !generating.is_empty() && cache.waiting_pipelines().next().is_none() {
        frames.0.fetch_add(1, Relaxed);
    } else {
        frames.0.store(0, Relaxed);
    }
}

/// Detaches the camera's map from the sky and keeps the finished result.
fn freeze(
    mut commands: Commands,
    frames: Res<GoodFrames>,
    cameras: Query<(Entity, &EnvironmentMapLight), With<AtmosphereEnvironmentMapLight>>,
) {
    if frames.0.load(Relaxed) < ENOUGH {
        return;
    }
    for (camera, finished) in &cameras {
        // Removing the source also stops the passes that draw and filter it, but
        // Bevy takes the finished map with it, so put that back.
        commands
            .entity(camera)
            .remove::<(AtmosphereEnvironmentMapLight, GeneratedEnvironmentMapLight)>()
            .insert(finished.clone());
    }
}
