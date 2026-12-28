//! How much of one core the mixer needs with every voice of the budget
//! playing, in stereo, resampled and dampened.
//!
//!   cargo run --release -p game_audio --example mix_bench
use game_audio::assets::Clip;
use game_audio::mixer::*;
use std::sync::Arc;
use std::time::Instant;

fn main() {
    let clip = Arc::new(Clip::new((0..2 * 44_100).map(|i| (i * 7919 % 20_000) as i16 - 10_000).collect(), 2, 44_100));
    let mut mixer = Mixer::default();
    for category in Category::ALL {
        for i in 0..category.budget() {
            let tone = Tone { gain: 0.2, pan: i as f32 / 12.0, cutoff: 3000.0, speed: 1.03, echo: 0.3, ..Tone::default() };
            let clip = clip.clone();
            mixer.play(Playback { clip, category, tone, priority: 1.0, looped: true, fade_in: 0.0, delay: 0.0, offset: 0.0 });
        }
    }
    let seconds = 60;
    let mut block = [[0.0; 2]; BLOCK];
    let mut slowest = 0.0f64;
    let start = Instant::now();
    for _ in 0..seconds * RATE as usize / BLOCK {
        let t = Instant::now();
        mixer.render(&mut block);
        slowest = slowest.max(t.elapsed().as_secs_f64());
    }
    let spent = start.elapsed().as_secs_f64();
    println!(
        "{} voices: {:.2}% of a core; a block of {:.1} ms takes {:.3} ms on average, {:.3} ms at most",
        mixer.voices(),
        spent / seconds as f64 * 100.0,
        BLOCK as f64 / RATE as f64 * 1000.0,
        spent * 1000.0 / (seconds * RATE as usize / BLOCK) as f64,
        slowest * 1000.0
    );
}
