//! The sound library: every sound the game can make, the files behind it, and
//! how to decode them.
use crate::mixer::Category;
use crate::synthesis;
use bevy::asset::io::Reader;
use bevy::asset::{AssetLoader, LoadContext};
use bevy::prelude::*;
use std::io::Cursor;
use std::sync::Arc;

/// A decoded sound, shared by every voice that plays it.
#[derive(Asset, TypePath, Clone, Debug)]
pub struct Clip {
    /// Interleaved if there are two channels.
    samples: Arc<[i16]>,
    channels: usize,
    pub rate: u32,
}

impl Clip {
    pub fn new(samples: Vec<i16>, channels: usize, rate: u32) -> Self {
        assert!(channels == 1 || channels == 2, "mono or stereo only");
        Clip { samples: samples.into(), channels, rate }
    }

    /// From mono samples between -1 and 1.
    pub fn mono(samples: &[f32], rate: u32) -> Self {
        Clip::new(samples.iter().map(|s| (s.clamp(-1.0, 1.0) * i16::MAX as f32) as i16).collect(), 1, rate)
    }

    pub fn frames(&self) -> usize {
        self.samples.len() / self.channels
    }

    pub fn seconds(&self) -> f32 {
        self.frames() as f32 / self.rate as f32
    }

    /// Left and right, between -1 and 1.
    #[inline]
    pub fn frame(&self, i: usize) -> (f32, f32) {
        const SCALE: f32 = 1.0 / 32768.0;
        let k = i * self.channels;
        let l = self.samples[k] as f32 * SCALE;
        (l, if self.channels == 2 { self.samples[k + 1] as f32 * SCALE } else { l })
    }

    pub fn decode(bytes: &[u8], extension: &str) -> Result<Clip, ClipError> {
        let bad = |e: String| ClipError::Decode(e);
        let (samples, channels, rate) = match extension {
            "wav" => {
                let mut r = hound::WavReader::new(Cursor::new(bytes)).map_err(|e| bad(e.to_string()))?;
                let spec = r.spec();
                if spec.bits_per_sample != 16 || spec.sample_format != hound::SampleFormat::Int {
                    return Err(bad("only 16-bit WAV files are supported".into()));
                }
                let samples: Result<Vec<i16>, _> = r.samples::<i16>().collect();
                (samples.map_err(|e| bad(e.to_string()))?, spec.channels as usize, spec.sample_rate)
            }
            "ogg" => {
                let mut r = lewton::inside_ogg::OggStreamReader::new(Cursor::new(bytes)).map_err(|e| bad(e.to_string()))?;
                let mut samples = Vec::new();
                while let Some(packet) = r.read_dec_packet_itl().map_err(|e| bad(e.to_string()))? {
                    samples.extend(packet);
                }
                (samples, r.ident_hdr.audio_channels as usize, r.ident_hdr.audio_sample_rate)
            }
            other => return Err(bad(format!("unknown format '{other}'"))),
        };
        if !(1..=2).contains(&channels) || samples.len() < channels {
            return Err(bad(format!("{} samples in {channels} channels", samples.len())));
        }
        Ok(Clip::new(samples, channels, rate))
    }
}

#[derive(Debug)]
pub enum ClipError {
    Io(std::io::Error),
    Decode(String),
}

impl std::fmt::Display for ClipError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            ClipError::Io(e) => write!(f, "could not read the sound: {e}"),
            ClipError::Decode(e) => write!(f, "could not decode the sound: {e}"),
        }
    }
}

impl std::error::Error for ClipError {}

#[derive(Default, TypePath)]
pub(crate) struct ClipLoader;

impl AssetLoader for ClipLoader {
    type Asset = Clip;
    type Settings = ();
    type Error = ClipError;

    async fn load(&self, reader: &mut dyn Reader, _: &(), ctx: &mut LoadContext<'_>) -> Result<Clip, ClipError> {
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes).await.map_err(ClipError::Io)?;
        let extension = ctx.path().path().extension().and_then(|e| e.to_str()).unwrap_or_default().to_string();
        Clip::decode(&bytes, &extension)
    }

    fn extensions(&self) -> &[&str] {
        &["wav", "ogg"]
    }
}

/// Declares `Sound`: for each its category, level and files (variations, of
/// which one is picked at random), relative to `assets/audio`.
macro_rules! sounds {
    ($($name:ident: $category:ident, $level:literal, [$($file:literal),*];)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Sound { $($name),* }

        impl Sound {
            pub const ALL: &[Sound] = &[$(Sound::$name),*];

            pub fn category(self) -> Category {
                match self { $(Sound::$name => Category::$category),* }
            }
            /// Evens out how loud the recordings are, before the mixer's channels.
            pub fn level(self) -> f32 {
                match self { $(Sound::$name => $level),* }
            }
            /// Empty for sounds made by `synthesis`.
            pub fn files(self) -> &'static [&'static str] {
                match self { $(Sound::$name => &[$($file),*]),* }
            }
        }
    };
}

sounds! {
    KatanaClash: Melee, 0.7, ["combat/katana_clash_01.wav"];
    KatanaArmour: Melee, 0.5, ["combat/katana_armour_01.wav"];
    KatanaSwing: Melee, 0.35, ["combat/katana_swing_01.wav"];
    YariThrust: Melee, 0.9, ["combat/yari_thrust_01.wav"];
    MatchlockShot: Gunfire, 1.0, ["combat/matchlock_fire_01.wav"];
    MatchlockVolley: Gunfire, 1.5, ["combat/matchlock_volley_01.wav"];
    BowShot: Archery, 0.9, ["combat/yumi_release_01.wav"];
    ArrowVolley: Archery, 0.75, ["combat/arrow_volley_01.wav"];
    ArrowFlyby: Archery, 0.6, ["combat/arrow_flyby_01.wav"];
    ArrowHit: Archery, 0.7, ["combat/arrow_armour_01.wav"];
    GroundHit: Archery, 0.5, [];

    March: Marching, 2.2, ["movement/infantry_march_loop_01.wav"];
    MarchWet: Marching, 0.7, ["movement/infantry_march_wet_loop_01.ogg"];
    Run: Marching, 1.5, ["movement/infantry_run_loop_01.wav"];
    Hooves: Cavalry, 0.9, ["movement/cavalry_charge_loop_01.wav"];

    SelectInfantry: Feedback, 1.1, ["feedback/select_infantry_01.wav"];
    SelectArchers: Feedback, 1.4, ["feedback/select_archers_01.wav"];
    SelectCavalry: Feedback, 1.3, ["feedback/select_cavalry_01.wav"];
    SelectMatchlocks: Feedback, 1.5, ["feedback/select_matchlocks_01.wav"];
    SelectGeneral: Feedback, 0.9, ["feedback/select_general_01.wav"];
    SelectGroup: Feedback, 0.6, [];
    OrderMove: Feedback, 1.8, ["feedback/order_move_01.wav"];
    OrderAttack: Feedback, 0.9, ["feedback/order_attack_01.wav"];
    OrderCharge: Feedback, 0.65, ["feedback/order_charge_01.wav"];
    OrderHalt: Feedback, 0.8, ["feedback/order_halt_01.wav"];
    OrderFormation: Feedback, 1.0, ["feedback/order_formation_01.wav"];
    OrderInvalid: Feedback, 0.9, ["feedback/order_invalid_01.wav"];
    Stance: Feedback, 0.5, [];

    Horagai: Signal, 0.6, ["signals/horagai_01.wav"];
    Taiko: Signal, 1.0, ["signals/taiko_01.wav"];

    AckSelect: Voice, 0.7, ["voices/ack_select_01.wav", "voices/ack_select_02.wav", "voices/ack_select_03.wav"];
    AckMove: Voice, 0.7, ["voices/ack_move_01.wav", "voices/ack_move_02.wav"];
    AckAttack: Voice, 0.8, ["voices/ack_attack_01.wav", "voices/ack_attack_02.wav"];
    AckCharge: Voice, 0.8, ["voices/ack_charge_01.wav"];
    AckHalt: Voice, 0.7, ["voices/ack_halt_01.wav"];
    AckFormation: Voice, 0.7, ["voices/ack_formation_01.wav"];
    RallyCry: Voice, 0.9, ["voices/rally_01.wav"];
    GeneralLost: Voice, 1.0, ["voices/general_lost_01.wav"];
    EnemyFlees: Voice, 0.8, ["voices/enemy_flees_01.wav"];
    VictoryCheer: Voice, 1.0, ["voices/victory_01.wav"];
    WarCry: Voice, 0.7, ["feedback/order_charge_01.wav"];

    Wind: Ambience, 1.0, ["ambience/wind_loop_01.ogg"];
    Grass: Ambience, 0.9, ["ambience/grass_loop_01.ogg"];
    Leaves: Ambience, 0.7, ["ambience/leaves_loop_01.ogg"];
    Birds: Ambience, 0.6, ["ambience/birds_loop_01.ogg"];
    River: Ambience, 0.9, ["ambience/river_loop_01.ogg"];
    Mountain: Ambience, 1.0, ["ambience/mountain_loop_01.ogg"];
    Rain: Ambience, 0.8, ["ambience/rain_loop_01.ogg"];
    Crickets: Ambience, 0.7, ["ambience/crickets_loop_01.ogg"];
    Camp: Ambience, 0.9, ["ambience/camp_loop_01.ogg"];
    Rumble: Ambience, 1.4, ["ambience/rumble_loop_01.ogg"];
    Embers: Ambience, 0.9, ["ambience/embers_loop_01.ogg"];

    MusicMenu: Music, 1.0, ["music/menu_loop_01.ogg"];
    MusicDeployment: Music, 1.0, ["music/deployment_loop_01.ogg"];
    MusicApproach: Music, 1.0, ["music/approach_loop_01.ogg"];
    MusicSkirmish: Music, 1.0, ["music/skirmish_loop_01.ogg"];
    MusicMelee: Music, 1.0, ["music/melee_loop_01.ogg"];
    MusicLosing: Music, 1.0, ["music/losing_loop_01.ogg"];
    MusicRouting: Music, 1.0, ["music/routing_loop_01.ogg"];
    MusicVictory: Music, 1.0, ["music/victory_loop_01.ogg"];
    MusicDefeat: Music, 1.0, ["music/defeat_loop_01.ogg"];
    MusicCharge: Music, 0.7, ["music/charge_accent_01.ogg"];
}

impl Sound {
    /// The sounds simple enough to be computed when the game starts.
    pub fn synthesised(self) -> Option<Clip> {
        match self {
            Sound::GroundHit => Some(synthesis::thud()),
            Sound::SelectGroup => Some(synthesis::drum_tap()),
            Sound::Stance => Some(synthesis::wood_tick()),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;
    use std::path::Path;

    fn folder() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/audio")
    }

    #[test]
    fn every_sound_exists_and_decodes() {
        for &s in Sound::ALL {
            assert!(s.synthesised().is_some() != !s.files().is_empty(), "{s:?} needs files or a synthesiser, not both");
            for f in s.files() {
                let path = folder().join(f);
                let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{f}: {e}"));
                let clip = Clip::decode(&bytes, path.extension().unwrap().to_str().unwrap()).unwrap_or_else(|e| panic!("{f}: {e}"));
                assert!(clip.seconds() > 0.1, "{f} is {} s long", clip.seconds());
            }
        }
    }

    #[test]
    fn no_file_is_left_unused() {
        let used: BTreeSet<String> = Sound::ALL.iter().flat_map(|s| s.files()).map(|f| f.to_string()).collect();
        for dir in std::fs::read_dir(folder()).unwrap().flatten().filter(|d| d.path().is_dir()) {
            for f in std::fs::read_dir(dir.path()).unwrap().flatten() {
                let name = format!("{}/{}", dir.file_name().to_string_lossy(), f.file_name().to_string_lossy());
                if name.ends_with(".wav") || name.ends_with(".ogg") {
                    assert!(used.contains(&name), "nothing plays {name}");
                }
            }
        }
    }

    /// The battle music fades from one loop to another in step.
    #[test]
    fn battle_loops_are_equally_long() {
        use Sound::*;
        let frames = [MusicApproach, MusicSkirmish, MusicMelee, MusicLosing, MusicRouting]
            .map(|s| Clip::decode(&std::fs::read(folder().join(s.files()[0])).unwrap(), "ogg").unwrap())
            .map(|c| (c.frames(), c.rate));
        assert_eq!(frames, [(30 * 32000, 32000); 5]);
    }
}
