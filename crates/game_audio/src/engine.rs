//! What the other modules play sounds through, and where the mix goes.
//!
//! The mix is one endless stream that Bevy's audio plays like any sound. With
//! `--audio-capture FILE` it goes into a WAV file instead, in step with the
//! game's clock, so that a scripted battle always gives the same recording.
use crate::assets::{Clip, ClipError, Sound};
use crate::mixer::*;
use crate::settings::AudioSettings;
use crate::spatial::Listener;
use bevy::audio::{AudioPlayer, ChannelCount, Decodable, PlaybackSettings, SampleRate, Source};
use bevy::prelude::*;
use game_core::args::CliArgs;
use game_core::state::Content;
use rand::{RngExt, SeedableRng};
use rand_chacha::ChaCha8Rng;
use std::fs::File;
use std::io::BufWriter;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

/// A sound to play; plain values unless changed.
#[derive(Clone, Copy)]
pub struct Cue {
    pub sound: Sound,
    pub tone: Tone,
    /// Multiplies the loudness when voices compete.
    pub importance: f32,
    pub delay: f32,
    /// Vary the pitch by up to this much, so that repeats don't sound the same.
    pub vary: f32,
}

impl Cue {
    /// In the middle, whatever the camera does.
    pub fn new(sound: Sound) -> Self {
        Cue { sound, tone: Tone::default(), importance: 1.0, delay: 0.0, vary: 0.0 }
    }
    pub fn gain(mut self, gain: f32) -> Self {
        self.tone.gain *= gain;
        self
    }
    pub fn delay(mut self, seconds: f32) -> Self {
        self.delay += seconds;
        self
    }
    pub fn speed(mut self, speed: f32) -> Self {
        self.tone.speed *= speed;
        self
    }
    /// At a place on the field.
    pub fn at(sound: Sound, listener: &Listener, pos: Vec2) -> Self {
        Cue::new(sound).heard(listener, pos, listener.hear(pos))
    }
    /// At a place on the field, but sounding as the caller says.
    pub fn heard(mut self, listener: &Listener, pos: Vec2, tone: Tone) -> Self {
        self.tone = tone;
        self.vary = 0.09;
        self.delay += listener.delay(pos);
        self
    }
    /// Played and answered by the place as if from somewhere around the player.
    pub fn echoing(mut self, share: f32) -> Self {
        self.tone.echo = share;
        self
    }
    pub fn important(mut self, times: f32) -> Self {
        self.importance *= times;
        self
    }
}

/// Quieter than this isn't worth a voice.
const INAUDIBLE: f32 = 0.01;

#[derive(Resource)]
pub struct AudioEngine {
    mixer: Arc<Mutex<Mixer>>,
    /// By `Sound`, then by variation: None until loaded.
    clips: Vec<Vec<Option<Arc<Clip>>>>,
    /// By `Sound`: the variation played last.
    last: Vec<usize>,
    rng: ChaCha8Rng,
    pub ducker: Ducker,
}

impl Default for AudioEngine {
    fn default() -> Self {
        let mut engine = AudioEngine {
            mixer: Arc::default(),
            clips: vec![Vec::new(); Sound::ALL.len()],
            last: vec![usize::MAX; Sound::ALL.len()],
            rng: ChaCha8Rng::seed_from_u64(5),
            ducker: Ducker::default(),
        };
        for &s in Sound::ALL {
            if let Some(clip) = s.synthesised() {
                engine.add_clip(s, clip);
            }
        }
        engine
    }
}

impl AudioEngine {
    pub fn add_clip(&mut self, sound: Sound, clip: Clip) {
        self.clips[sound as usize].push(Some(Arc::new(clip)));
    }

    /// Files load in any order, but the layers of a piece of music belong
    /// together by number.
    fn set_clip(&mut self, sound: Sound, variation: usize, clip: Clip) {
        let clips = &mut self.clips[sound as usize];
        if clips.len() <= variation {
            clips.resize(variation + 1, None);
        }
        clips[variation] = Some(Arc::new(clip));
    }

    pub fn mixer(&self) -> MutexGuard<'_, Mixer> {
        // A panic elsewhere leaves nothing half-done in the mixer that matters.
        self.mixer.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Between 0 and 1.
    pub fn chance(&mut self) -> f32 {
        self.rng.random()
    }

    fn clip(&mut self, sound: Sound) -> Option<Arc<Clip>> {
        let i = self.variation(sound)?;
        self.clips[sound as usize][i].clone()
    }

    /// Picks a variation, but never the last one again if there is another.
    pub fn variation(&mut self, sound: Sound) -> Option<usize> {
        let clips = &self.clips[sound as usize];
        let loaded = || (0..clips.len()).filter(|&i| clips[i].is_some());
        let last = self.last[sound as usize];
        let fresh = loaded().filter(|&i| i != last).count();
        let i = match fresh {
            0 => loaded().next()?,
            n => loaded().filter(|&i| i != last).nth(self.rng.random_range(0..n))?,
        };
        self.last[sound as usize] = i;
        Some(i)
    }

    /// Starts the layers of a piece of music in the same instant, at `offset`
    /// seconds. All or none: a layer that isn't loaded would be missed for good.
    pub fn start_layers(&mut self, layers: &[(Sound, f32)], variation: usize, fade_in: f32, offset: f32) -> Option<Vec<VoiceId>> {
        let clips: Option<Vec<_>> = layers.iter().map(|&(s, _)| self.clips[s as usize].get(variation).cloned().flatten()).collect();
        let clips = clips?;
        let mut mixer = self.mixer();
        layers
            .iter()
            .zip(clips)
            .map(|(&(sound, gain), clip)| {
                mixer.play(Playback {
                    clip,
                    category: sound.category(),
                    tone: Tone { gain: gain * sound.level(), ..Tone::default() },
                    priority: f32::MAX,
                    looped: true,
                    fade_in,
                    delay: 0.0,
                    offset,
                })
            })
            .collect()
    }

    /// Plays a sound once. None if it can't be heard, isn't loaded yet, or
    /// more important sounds have used up the budget.
    pub fn play(&mut self, cue: Cue) -> Option<VoiceId> {
        if cue.tone.gain < INAUDIBLE {
            return None;
        }
        let clip = self.clip(cue.sound)?;
        let mut tone = cue.tone;
        tone.speed *= 1.0 + cue.vary * (self.chance() * 2.0 - 1.0);
        let priority = tone.gain * cue.importance;
        tone.gain *= cue.sound.level();
        let id = self.mixer().play(Playback {
            clip,
            category: cue.sound.category(),
            tone,
            priority,
            looped: false,
            fade_in: 0.0,
            delay: cue.delay,
            offset: 0.0,
        });
        if id.is_some() {
            debug!("{:?} gain {:.2} pan {:+.2}", cue.sound, cue.tone.gain, cue.tone.pan);
        }
        id
    }

    /// Starts a loop at a random point.
    pub fn start_loop(&mut self, sound: Sound, mut tone: Tone, fade_in: f32) -> Option<VoiceId> {
        let clip = self.clip(sound)?;
        let offset = self.chance() * clip.seconds();
        debug!("{sound:?} loop gain {:.2} pan {:+.2}", tone.gain, tone.pan);
        tone.gain *= sound.level();
        // Loops are ranked by whoever starts them, so they never give way here.
        let category = sound.category();
        self.mixer().play(Playback { clip, category, tone, priority: f32::MAX, looped: true, fade_in, delay: 0.0, offset })
    }

    pub fn set_loop(&self, id: VoiceId, sound: Sound, mut tone: Tone) -> bool {
        tone.gain *= sound.level();
        self.mixer().set_tone(id, tone)
    }

    pub fn stop(&self, id: VoiceId, fade: f32) {
        self.mixer().stop(id, fade);
    }
}

/// Keeps loops playing for the most audible of many sources: the voices go to
/// the best of them, follow their sources, and fade when these fall behind.
pub struct LoopBank<K> {
    category: Category,
    active: Vec<(K, Sound, VoiceId)>,
}

impl<K: PartialEq + Copy> LoopBank<K> {
    pub fn new(category: Category) -> Self {
        LoopBank { category, active: Vec::new() }
    }

    pub fn update(&mut self, engine: &mut AudioEngine, mut wanted: Vec<(K, Sound, Tone)>, fade: f32) {
        wanted.retain(|w| w.2.gain >= INAUDIBLE);
        // Those already playing have a head start, or two alike would take turns.
        let rank = |bank: &Self, w: &(K, Sound, Tone)| {
            let playing = bank.active.iter().any(|a| a.0 == w.0 && a.1 == w.1);
            w.2.gain * if playing { 1.3 } else { 1.0 }
        };
        wanted.sort_by(|a, b| rank(self, b).total_cmp(&rank(self, a)));
        wanted.truncate(self.category.budget());
        self.active.retain(|&(key, sound, id)| {
            let keep = wanted.iter().any(|w| w.0 == key && w.1 == sound);
            if !keep {
                engine.stop(id, fade);
            }
            keep
        });
        for (key, sound, tone) in wanted {
            match self.active.iter().find(|a| a.0 == key && a.1 == sound) {
                Some(&(_, _, id)) => {
                    engine.set_loop(id, sound, tone);
                }
                None => {
                    if let Some(id) = engine.start_loop(sound, tone, fade) {
                        self.active.push((key, sound, id));
                    }
                }
            }
        }
    }
}

/// The mix as something Bevy can play.
#[derive(Asset, TypePath, Clone)]
pub(crate) struct Stream(Arc<Mutex<Mixer>>);

pub(crate) struct StreamDecoder {
    mixer: Arc<Mutex<Mixer>>,
    block: [[f32; 2]; BLOCK],
    /// The next sample within the block.
    at: usize,
}

impl Iterator for StreamDecoder {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        if self.at == BLOCK * 2 {
            self.mixer.lock().unwrap_or_else(|e| e.into_inner()).render(&mut self.block);
            self.at = 0;
        }
        let sample = self.block[self.at / 2][self.at % 2];
        self.at += 1;
        Some(sample)
    }
}

impl Source for StreamDecoder {
    fn current_span_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> ChannelCount {
        ChannelCount::new(2).unwrap()
    }
    fn sample_rate(&self) -> SampleRate {
        SampleRate::new(RATE).unwrap()
    }
    fn total_duration(&self) -> Option<Duration> {
        None
    }
}

impl Decodable for Stream {
    type Decoder = StreamDecoder;
    fn decoder(&self) -> StreamDecoder {
        StreamDecoder { mixer: self.0.clone(), block: [[0.0; 2]; BLOCK], at: BLOCK * 2 }
    }
}

/// Where the mix goes.
#[derive(Resource)]
pub(crate) enum Output {
    /// `--mute`: no sounds are loaded or chosen at all.
    Off,
    /// The audio thread asks for the mix. If there is no device nobody does,
    /// and the game discards it so that sounds still end.
    Device { last_frames: u64, waited: f32, owed: f32 },
    /// Into a file, by the game's clock.
    Capture { file: hound::WavWriter<BufWriter<File>>, owed: f32, unsaved: usize },
}

pub(crate) fn is_on(output: Option<Res<Output>>) -> bool {
    output.is_some_and(|o| !matches!(*o, Output::Off))
}

pub(crate) fn open_output(mut commands: Commands, args: Res<CliArgs>, engine: Res<AudioEngine>, mut streams: ResMut<Assets<Stream>>) {
    let output = if let Some(path) = args.get("--audio-capture") {
        let spec = hound::WavSpec { channels: 2, sample_rate: RATE, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
        match hound::WavWriter::create(path, spec) {
            Ok(file) => Output::Capture { file, owed: 0.0, unsaved: 0 },
            Err(e) => {
                error!("can't capture the sound to {path}: {e}");
                Output::Off
            }
        }
    } else if args.has("--mute") {
        Output::Off
    } else {
        commands.spawn((AudioPlayer(streams.add(Stream(engine.mixer.clone()))), PlaybackSettings::ONCE));
        Output::Device { last_frames: 0, waited: 0.0, owed: 0.0 }
    };
    commands.insert_resource(output);
}

/// Mixes `seconds` of sound on this thread; what doesn't fill a block is owed.
fn pump(mixer: &mut Mixer, owed: &mut f32, seconds: f32, mut take: impl FnMut(&[[f32; 2]; BLOCK])) {
    *owed += seconds * RATE as f32;
    let mut block = [[0.0; 2]; BLOCK];
    while *owed >= BLOCK as f32 {
        mixer.render(&mut block);
        take(&block);
        *owed -= BLOCK as f32;
    }
}

pub(crate) fn feed_output(time: Res<Time>, engine: Res<AudioEngine>, mut output: ResMut<Output>) {
    match &mut *output {
        Output::Off => {}
        Output::Device { last_frames, waited, owed } => {
            let mut mixer = engine.mixer();
            if mixer.frames() != *last_frames {
                *waited = 0.0;
            } else {
                *waited += time.delta_secs();
            }
            if *waited > 1.0 {
                warn_once!("no audio device is playing the sound");
                pump(&mut mixer, owed, time.delta_secs(), |_| {});
            }
            *last_frames = mixer.frames();
        }
        Output::Capture { file, owed, unsaved } => {
            pump(&mut engine.mixer(), owed, time.delta_secs(), |block| {
                for s in block.iter().flatten() {
                    if let Err(e) = file.write_sample((s * i16::MAX as f32) as i16) {
                        error_once!("can't write the captured sound: {e}");
                    }
                }
                *unsaved += BLOCK;
            });
            // The header is brought up to date now and then: the game may be closed at any time.
            if *unsaved > RATE as usize / 2 {
                *unsaved = 0;
                if let Err(e) = file.flush() {
                    error_once!("can't write the captured sound: {e}");
                }
            }
        }
    }
}

/// Files on their way.
#[derive(Resource, Default)]
pub(crate) struct Loading(Vec<(Sound, usize, Handle<Clip>)>);

pub(crate) fn load_clips(
    assets: Res<AssetServer>,
    content: Res<Content>,
    output: Res<Output>,
    mut engine: ResMut<AudioEngine>,
    mut loading: ResMut<Loading>,
) {
    let files = Sound::ALL.iter().flat_map(|&sound| sound.files().iter().enumerate().map(move |(i, f)| (sound, i, format!("audio/{f}"))));
    // A recording must not depend on how fast the files load.
    if matches!(*output, Output::Capture { .. }) {
        for (sound, i, file) in files {
            let extension = file.rsplit('.').next().unwrap_or_default();
            match std::fs::read(content.assets.join(&file)).map_err(ClipError::Io).and_then(|bytes| Clip::decode(&bytes, extension)) {
                Ok(clip) => engine.set_clip(sound, i, clip),
                Err(e) => error!("{file}: {e}"),
            }
        }
        return;
    }
    loading.0.extend(files.map(|(sound, i, file)| (sound, i, assets.load(file))));
}

/// Takes over each clip once it is there. A missing one was reported by the
/// asset server, and the game goes on without it.
pub(crate) fn collect_clips(mut loading: ResMut<Loading>, clips: Res<Assets<Clip>>, mut engine: ResMut<AudioEngine>) {
    if loading.0.is_empty() {
        return;
    }
    loading.0.retain(|(sound, i, handle)| match clips.get(handle) {
        Some(clip) => {
            engine.set_clip(*sound, *i, clip.clone());
            false
        }
        None => true,
    });
}

/// Hands the player's volumes and the ducking to the mixer.
pub(crate) fn set_volumes(time: Res<Time<Real>>, settings: Res<AudioSettings>, mut engine: ResMut<AudioEngine>) {
    let engine = &mut *engine;
    engine.ducker.update(time.delta_secs());
    let mut mixer = engine.mixer.lock().unwrap_or_else(|e| e.into_inner());
    for c in Channel::ALL {
        mixer.set_bus(c, settings.gain(c) * engine.ducker.gain(c));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::time::TimeUpdateStrategy;

    /// On a machine without a sound card nobody asks for the mix.
    #[test]
    fn sounds_end_without_a_device() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(16)))
            .init_resource::<AudioEngine>()
            .insert_resource(Output::Device { last_frames: 0, waited: 0.0, owed: 0.0 })
            .add_systems(Update, feed_output);
        let voices = |app: &App| app.world().resource::<AudioEngine>().mixer().voices();
        app.world_mut().resource_mut::<AudioEngine>().play(Cue::new(Sound::SelectGroup)).unwrap();
        assert_eq!(voices(&app), 1);
        for _ in 0..120 {
            app.update();
        }
        assert_eq!(voices(&app), 0);
    }

    #[test]
    fn no_variation_is_played_twice_in_a_row() {
        let mut engine = AudioEngine::default();
        for _ in 0..4 {
            engine.add_clip(Sound::KatanaClash, Clip::mono(&[0.1; 480], RATE));
        }
        let picked: Vec<_> = (0..200).map(|_| engine.variation(Sound::KatanaClash).unwrap()).collect();
        assert!(picked.windows(2).all(|w| w[0] != w[1]));
        assert!((0..4).all(|i| picked.iter().filter(|&&p| p == i).count() > 20), "all of them are played");
        engine.add_clip(Sound::Brace, Clip::mono(&[0.1; 480], RATE));
        assert_eq!((engine.variation(Sound::Brace), engine.variation(Sound::Brace)), (Some(0), Some(0)));
    }

    #[test]
    fn a_bank_plays_the_loudest_and_lets_the_rest_go() {
        let mut engine = AudioEngine::default();
        engine.add_clip(Sound::Hooves, Clip::mono(&[0.1; 4800], RATE));
        let mut bank = LoopBank::new(Category::Cavalry);
        let wanted =
            |loudest: i32| (0..9).map(move |k| (k, Sound::Hooves, Tone { gain: 1.0 / (1.0 + (k - loudest).abs() as f32), ..default() }));
        let keys = |bank: &LoopBank<i32>| {
            let mut k: Vec<i32> = bank.active.iter().map(|a| a.0).collect();
            k.sort();
            k
        };
        bank.update(&mut engine, wanted(0).collect(), 0.1);
        assert_eq!(keys(&bank), [0, 1, 2, 3]);
        bank.update(&mut engine, wanted(8).collect(), 0.1);
        assert_eq!(keys(&bank), [5, 6, 7, 8]);
        assert_eq!(engine.mixer().playing(Category::Cavalry), 4);
        bank.update(&mut engine, Vec::new(), 0.1);
        assert_eq!(engine.mixer().playing(Category::Cavalry), 0);
    }
}
