//! Sounds computed when the game starts, for cues too simple to need a
//! recording. Music and ambience are rendered ahead of time by `tools/audio`.
use crate::assets::Clip;
use rand::{RngExt, SeedableRng};
use rand_chacha::ChaCha8Rng;
use std::f32::consts::TAU;

const RATE: u32 = 24_000;

fn render(seconds: f32, mut f: impl FnMut(f32, f32) -> f32) -> Clip {
    let mut rng = ChaCha8Rng::seed_from_u64(11);
    let n = (seconds * RATE as f32) as usize;
    let samples: Vec<f32> = (0..n)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            // The last hundredth of a second fades, so that it can't click.
            f(t, rng.random::<f32>() * 2.0 - 1.0) * ((seconds - t) * 100.0).min(1.0)
        })
        .collect();
    Clip::mono(&samples, RATE)
}

/// An arrow or a ball striking the ground.
pub fn thud() -> Clip {
    render(0.2, |t, noise| (t * 90.0 * TAU).sin() * (-t * 30.0).exp() * 0.7 + noise * (-t * 80.0).exp() * 0.3)
}

/// A small drum: several units selected at once.
pub fn drum_tap() -> Clip {
    let mut phase = 0.0;
    render(0.4, |t, noise| {
        phase += (95.0 + 70.0 * (-t * 25.0).exp()) / RATE as f32 * TAU;
        phase.sin() * (-t * 11.0).exp() * 0.8 + noise * (-t * 120.0).exp() * 0.2
    })
}

/// A woodblock: a change of stance.
pub fn wood_tick() -> Clip {
    render(0.12, |t, _| ((t * 1150.0 * TAU).sin() + 0.5 * (t * 3100.0 * TAU).sin()) * (-t * 60.0).exp() * 0.6)
}
