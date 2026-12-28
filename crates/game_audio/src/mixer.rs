//! The mixer: adds up the playing voices into one stereo stream.
//!
//! It knows nothing of Bevy or of battles. Each category has a budget of
//! voices; when it is used up, a new sound takes the place of the least
//! important one or isn't played. The game changes gain, position and
//! muffling while a voice plays, and the mixer glides to the new values. The
//! voices share one echo, that of the place, and a limiter keeps the sum from
//! clipping.
use crate::assets::Clip;
use crate::space::{Reverb, Room};
use std::sync::Arc;

/// Frames a second of the mixed stream.
pub const RATE: u32 = 48_000;
/// Frames mixed at once (5 ms).
pub const BLOCK: usize = 256;
/// The loudest sample the limiter lets through.
const CEILING: f32 = 0.95;
/// How long a voice that has to make room takes to fade.
const STEAL_FADE: f32 = 0.02;

/// What the player has a volume slider for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channel {
    Combat,
    Movement,
    Feedback,
    Environment,
    Music,
    Voices,
}

impl Channel {
    pub const ALL: [Channel; 6] =
        [Channel::Combat, Channel::Movement, Channel::Feedback, Channel::Environment, Channel::Music, Channel::Voices];
}

/// What shares a budget of voices.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    Melee,
    Gunfire,
    Archery,
    /// The roar of men fighting or fleeing.
    Crowd,
    /// A cry, of one man, many, or a horse.
    Cry,
    /// What men do with their hands: loading, lowering spears, breaking fences.
    Handling,
    Marching,
    Cavalry,
    Ambience,
    /// Now and then: a crow, a banner, a horn far away.
    Detail,
    Voice,
    Feedback,
    Signal,
    Music,
}

impl Category {
    pub const ALL: [Category; 14] = [
        Category::Melee,
        Category::Gunfire,
        Category::Archery,
        Category::Crowd,
        Category::Cry,
        Category::Handling,
        Category::Marching,
        Category::Cavalry,
        Category::Ambience,
        Category::Detail,
        Category::Voice,
        Category::Feedback,
        Category::Signal,
        Category::Music,
    ];

    /// Most voices at once.
    pub fn budget(self) -> usize {
        match self {
            Category::Melee => 12,
            Category::Gunfire => 10,
            Category::Archery => 8,
            Category::Crowd => 4,
            Category::Cry => 8,
            Category::Handling => 3,
            Category::Marching => 8,
            Category::Cavalry => 4,
            Category::Ambience => 4,
            Category::Detail => 3,
            Category::Voice => 4,
            Category::Feedback => 2,
            Category::Signal => 2,
            // The layers of a piece, and an accent.
            Category::Music => 6,
        }
    }

    pub fn channel(self) -> Channel {
        match self {
            Category::Melee | Category::Gunfire | Category::Archery | Category::Crowd | Category::Cry | Category::Handling => {
                Channel::Combat
            }
            Category::Marching | Category::Cavalry => Channel::Movement,
            Category::Ambience | Category::Detail => Channel::Environment,
            Category::Voice => Channel::Voices,
            // Horns and drums tell the player something, as the cues do.
            Category::Feedback | Category::Signal => Channel::Feedback,
            Category::Music => Channel::Music,
        }
    }
}

/// How a voice sounds; can change while it plays.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tone {
    pub gain: f32,
    /// -1 is left, 1 is right.
    pub pan: f32,
    /// How much of the recording's own stereo is left: 0 for a point.
    pub width: f32,
    /// Everything above this frequency (Hz) is dampened.
    pub cutoff: f32,
    /// Playback speed, which is also pitch.
    pub speed: f32,
    /// How much of it the place answers, from 0 to 1.
    pub echo: f32,
}

impl Default for Tone {
    fn default() -> Self {
        Tone { gain: 1.0, pan: 0.0, width: 1.0, cutoff: 20_000.0, speed: 1.0, echo: 0.0 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct VoiceId(u64);

/// A request to play a clip.
#[derive(Clone)]
pub struct Playback {
    pub clip: Arc<Clip>,
    pub category: Category,
    pub tone: Tone,
    /// Compared within the category when its budget is used up.
    pub priority: f32,
    pub looped: bool,
    /// Seconds.
    pub fade_in: f32,
    pub delay: f32,
    /// Where in the clip to start, in seconds.
    pub offset: f32,
}

struct Voice {
    id: VoiceId,
    clip: Arc<Clip>,
    category: Category,
    tone: Tone,
    priority: f32,
    looped: bool,
    delay: usize,
    /// In frames of the clip.
    at: f64,
    /// Goes from 0 to 1 when fading in and back when fading out.
    fade: f32,
    fade_step: f32,
    /// What the last block ended with: left, right. None before the first.
    gains: Option<(f32, f32)>,
    low: (f32, f32),
}

impl Voice {
    fn leaving(&self) -> bool {
        self.fade_step < 0.0
    }

    fn leave(&mut self, seconds: f32) {
        self.fade_step = -1.0 / (seconds.max(0.001) * RATE as f32);
    }

    /// How much it would be missed. The tail of a clip is worth less than its start.
    fn worth(&self) -> f32 {
        let played = if self.looped { 0.0 } else { (self.at / self.clip.frames() as f64) as f32 };
        self.priority * (1.0 - 0.8 * played)
    }

    /// Adds a block to `out`, and what the place hears of it to `sent`; false
    /// when the voice has ended.
    fn render(&mut self, out: &mut [[f32; 2]; BLOCK], sent: &mut [[f32; 2]; BLOCK], bus: f32) -> bool {
        let angle = (self.tone.pan.clamp(-1.0, 1.0) + 1.0) * std::f32::consts::FRAC_PI_4;
        let gain = self.tone.gain * bus * std::f32::consts::SQRT_2;
        let to = (gain * angle.cos(), gain * angle.sin());
        let from = self.gains.unwrap_or(to);
        self.gains = Some(to);
        let dampen = 1.0 - (-std::f32::consts::TAU * self.tone.cutoff.clamp(20.0, 20_000.0) / RATE as f32).exp();
        let step = self.tone.speed as f64 * self.clip.rate as f64 / RATE as f64;
        let frames = self.clip.frames();
        // Needn't glide: a step in it is lost in the echo itself.
        let echo = self.tone.echo;
        // Layers of the music wait their turn in silence, but keep the beat.
        if self.looped && self.delay == 0 && !self.leaving() && from == (0.0, 0.0) && to == (0.0, 0.0) {
            self.fade = (self.fade + self.fade_step * BLOCK as f32).min(1.0);
            self.at = (self.at + step * BLOCK as f64) % frames as f64;
            return true;
        }
        for (i, o) in out.iter_mut().enumerate() {
            if self.delay > 0 {
                self.delay -= 1;
                continue;
            }
            let k = self.at as usize;
            if k >= frames {
                return false;
            }
            let next = match k + 1 {
                n if n < frames => n,
                _ if self.looped => 0,
                _ => k,
            };
            let part = (self.at - k as f64) as f32;
            let (a, b) = (self.clip.frame(k), self.clip.frame(next));
            let (l, r) = (a.0 + (b.0 - a.0) * part, a.1 + (b.1 - a.1) * part);
            let mid = (l + r) * 0.5;
            let side = (l - r) * 0.5 * self.tone.width;
            self.low.0 += dampen * (mid + side - self.low.0);
            self.low.1 += dampen * (mid - side - self.low.1);
            let t = (i + 1) as f32 / BLOCK as f32;
            let l = self.low.0 * (from.0 + (to.0 - from.0) * t) * self.fade;
            let r = self.low.1 * (from.1 + (to.1 - from.1) * t) * self.fade;
            o[0] += l;
            o[1] += r;
            sent[i][0] += l * echo;
            sent[i][1] += r * echo;
            self.fade = (self.fade + self.fade_step).min(1.0);
            if self.fade <= 0.0 && self.leaving() {
                return false;
            }
            self.at += step;
            if self.looped && self.at >= frames as f64 {
                self.at -= frames as f64;
            }
        }
        true
    }
}

pub struct Mixer {
    voices: Vec<Voice>,
    buses: [f32; Channel::ALL.len()],
    last_id: u64,
    frames: u64,
    /// The limiter looks one block ahead, so the stream lags by one.
    ahead: [[f32; 2]; BLOCK],
    limit: f32,
    reverb: Reverb,
}

impl Default for Mixer {
    fn default() -> Self {
        Mixer {
            voices: Vec::new(),
            buses: [1.0; Channel::ALL.len()],
            last_id: 0,
            frames: 0,
            ahead: [[0.0; 2]; BLOCK],
            limit: 1.0,
            reverb: Reverb::default(),
        }
    }
}

/// The gain that keeps a block under the ceiling.
fn allowed(block: &[[f32; 2]; BLOCK]) -> f32 {
    let peak = block.iter().flatten().fold(0.0f32, |m, s| m.max(s.abs()));
    (CEILING / peak.max(CEILING)).min(1.0)
}

impl Mixer {
    /// Starts a voice, unless the category is full of more important ones.
    pub fn play(&mut self, p: Playback) -> Option<VoiceId> {
        let rivals = self.voices.iter_mut().filter(|v| v.category == p.category && !v.leaving());
        let mut count = 0;
        let mut least: Option<&mut Voice> = None;
        for v in rivals {
            count += 1;
            if least.as_ref().is_none_or(|l| v.worth() < l.worth()) {
                least = Some(v);
            }
        }
        if count >= p.category.budget() {
            let least = least.filter(|v| v.worth() <= p.priority)?;
            least.leave(STEAL_FADE);
        }
        self.last_id += 1;
        let id = VoiceId(self.last_id);
        let start = (p.offset as f64 * p.clip.rate as f64) % p.clip.frames() as f64;
        self.voices.push(Voice {
            id,
            category: p.category,
            tone: p.tone,
            priority: p.priority,
            looped: p.looped,
            delay: (p.delay.max(0.0) * RATE as f32) as usize,
            at: start.max(0.0),
            fade: if p.fade_in > 0.0 { 0.0 } else { 1.0 },
            fade_step: if p.fade_in > 0.0 { 1.0 / (p.fade_in * RATE as f32) } else { 0.0 },
            gains: None,
            low: (0.0, 0.0),
            clip: p.clip,
        });
        Some(id)
    }

    /// Changes how a voice sounds; false if it has ended.
    pub fn set_tone(&mut self, id: VoiceId, tone: Tone) -> bool {
        match self.voices.iter_mut().find(|v| v.id == id && !v.leaving()) {
            Some(v) => {
                v.tone = tone;
                true
            }
            None => false,
        }
    }

    pub fn stop(&mut self, id: VoiceId, fade: f32) {
        if let Some(v) = self.voices.iter_mut().find(|v| v.id == id && !v.leaving()) {
            v.leave(fade);
        }
    }

    /// Where a voice is in its clip, in seconds.
    pub fn position(&self, id: VoiceId) -> Option<f32> {
        self.voices.iter().find(|v| v.id == id).map(|v| (v.at / v.clip.rate as f64) as f32)
    }

    pub fn set_bus(&mut self, channel: Channel, gain: f32) {
        self.buses[channel as usize] = gain;
    }

    /// The place that answers from now on.
    pub fn set_room(&mut self, room: Room) {
        self.reverb.set(room);
    }

    /// Voices in a category, without those fading out.
    pub fn playing(&self, category: Category) -> usize {
        self.voices.iter().filter(|v| v.category == category && !v.leaving()).count()
    }

    /// All voices, with those fading out.
    pub fn voices(&self) -> usize {
        self.voices.len()
    }

    /// Frames mixed since the start.
    pub fn frames(&self) -> u64 {
        self.frames
    }

    /// Mixes the next block.
    pub fn render(&mut self, out: &mut [[f32; 2]; BLOCK]) {
        let mut next = [[0.0f32; 2]; BLOCK];
        let buses = self.buses;
        let mut sent = [[0.0f32; 2]; BLOCK];
        self.voices.retain_mut(|v| v.render(&mut next, &mut sent, buses[v.category.channel() as usize]));
        self.reverb.render(&sent, &mut next);
        // Both ends of the glide are low enough for the block being sent: its
        // start was already chosen with this block in view.
        let recovered = self.limit + (1.0 - self.limit) * 0.03;
        let to = recovered.min(allowed(&self.ahead)).min(allowed(&next));
        for (i, (o, s)) in out.iter_mut().zip(&self.ahead).enumerate() {
            let g = self.limit + (to - self.limit) * (i + 1) as f32 / BLOCK as f32;
            *o = [s[0] * g, s[1] * g];
        }
        self.limit = to;
        self.ahead = next;
        self.frames += BLOCK as u64;
    }
}

/// Lowers the other channels for a moment so that something important is
/// heard, then lets them come back.
#[derive(Default)]
pub struct Ducker {
    /// 1 when fully ducked.
    depth: f32,
    hold: f32,
    amount: f32,
    /// How loud a blast just now was, from 0 to 1; wears off quickly.
    blast: f32,
}

impl Ducker {
    const ATTACK: f32 = 0.15;
    const RELEASE: f32 = 3.0;
    /// How far a blast pushes music and ambience back, and for how long.
    const BLAST: f32 = 0.45;
    const BLAST_RELEASE: f32 = 1.2;

    /// `amount` 1 is for the gravest news. A lesser one doesn't cut a greater short.
    pub fn duck(&mut self, amount: f32, seconds: f32) {
        if amount >= self.amount * self.depth {
            self.amount = amount;
            self.hold = seconds;
        }
    }

    /// A volley or a charge close by: what plays in the background makes room.
    pub fn blast(&mut self, loudness: f32) {
        self.blast = self.blast.max(loudness.clamp(0.0, 1.0));
    }

    pub fn update(&mut self, dt: f32) {
        self.blast = (self.blast - dt / Self::BLAST_RELEASE).max(0.0);
        if self.hold > 0.0 {
            self.hold -= dt;
            self.depth = (self.depth + dt / Self::ATTACK).min(1.0);
        } else {
            self.depth = (self.depth - dt / Self::RELEASE).max(0.0);
        }
    }

    pub fn gain(&self, channel: Channel) -> f32 {
        let floor = match channel {
            Channel::Music => 0.2,
            Channel::Combat | Channel::Movement => 0.35,
            Channel::Environment => 0.4,
            Channel::Feedback | Channel::Voices => 1.0,
        };
        let behind = matches!(channel, Channel::Music | Channel::Environment);
        let pushed = if behind { 1.0 - Self::BLAST * self.blast } else { 1.0 };
        (1.0 - (1.0 - floor) * self.amount * self.depth) * pushed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The reverb is never quite still; see space.rs.
    const SILENCE: f32 = 1e-20;

    /// 400 Hz: whole tenths of a second loop without a seam.
    fn tone(seconds: f32) -> Arc<Clip> {
        let n = (seconds * RATE as f32) as usize;
        let wave = |i| (i as f32 / 120.0 * std::f32::consts::TAU).sin() * 0.9;
        Arc::new(Clip::mono(&(0..n).map(wave).collect::<Vec<_>>(), RATE))
    }

    fn request(clip: &Arc<Clip>, category: Category) -> Playback {
        Playback {
            clip: clip.clone(),
            category,
            tone: Tone::default(),
            priority: 1.0,
            looped: false,
            fade_in: 0.0,
            delay: 0.0,
            offset: 0.0,
        }
    }

    fn render(m: &mut Mixer, seconds: f32) -> Vec<[f32; 2]> {
        let mut all = Vec::new();
        while all.len() < (seconds * RATE as f32) as usize {
            let mut block = [[0.0; 2]; BLOCK];
            m.render(&mut block);
            all.extend(block);
        }
        all
    }

    fn energy(x: &[[f32; 2]]) -> (f32, f32) {
        x.iter().fold((0.0, 0.0), |e, s| (e.0 + s[0] * s[0], e.1 + s[1] * s[1]))
    }

    #[test]
    fn a_full_mix_never_clips() {
        let clip = tone(1.0);
        let mut m = Mixer::default();
        for c in Category::ALL {
            for _ in 0..c.budget() {
                // Out of phase starts, so that the peaks come at odd moments.
                m.play(Playback { delay: m.voices() as f32 * 0.003, ..request(&clip, c) }).unwrap();
            }
        }
        assert_eq!(m.voices(), Category::ALL.iter().map(|c| c.budget()).sum::<usize>());
        let peak = render(&mut m, 1.4).iter().flatten().fold(0.0f32, |p, s| p.max(s.abs()));
        assert!(peak <= CEILING + 1e-4 && peak > 0.5, "peak {peak}");
        assert_eq!(m.voices(), 0, "one-shots end by themselves");
    }

    #[test]
    fn pan_moves_the_sound_and_keeps_its_power() {
        let clip = tone(0.5);
        let heard = |pan| {
            let mut m = Mixer::default();
            m.play(Playback { tone: Tone { gain: 0.3, pan, width: 0.0, ..Tone::default() }, ..request(&clip, Category::Melee) });
            energy(&render(&mut m, 0.5))
        };
        let (centre, left) = (heard(0.0), heard(-0.8));
        assert!((centre.0 / centre.1 - 1.0).abs() < 0.01);
        assert!(left.0 > left.1 * 10.0);
        assert!(((left.0 + left.1) / (centre.0 + centre.1) - 1.0).abs() < 0.02);
    }

    #[test]
    fn a_low_cutoff_dampens_high_notes() {
        let n = RATE as usize / 2;
        let clip = Arc::new(Clip::mono(&(0..n).map(|i| if i % 6 < 3 { 0.5 } else { -0.5 }).collect::<Vec<_>>(), RATE));
        let heard = |cutoff| {
            let mut m = Mixer::default();
            m.play(Playback { tone: Tone { cutoff, ..Tone::default() }, ..request(&clip, Category::Melee) });
            energy(&render(&mut m, 0.4)).0
        };
        assert!(heard(1000.0) < heard(20_000.0) * 0.1);
    }

    #[test]
    fn a_full_category_makes_room_only_for_something_better() {
        let clip = tone(2.0);
        let mut m = Mixer::default();
        for _ in 0..Category::Archery.budget() {
            m.play(request(&clip, Category::Archery)).unwrap();
        }
        assert!(m.play(Playback { priority: 0.5, ..request(&clip, Category::Archery) }).is_none());
        assert!(m.play(Playback { priority: 2.0, ..request(&clip, Category::Archery) }).is_some());
        assert_eq!(m.playing(Category::Archery), Category::Archery.budget());
        assert!(m.play(request(&clip, Category::Melee)).is_some(), "another category has its own budget");
        // Sounds that have nearly ended give way even to lesser ones.
        render(&mut m, 1.8);
        assert!(m.play(Playback { priority: 0.5, ..request(&clip, Category::Archery) }).is_some());
    }

    #[test]
    fn loops_go_on_and_fade_when_stopped() {
        let clip = tone(0.1);
        let mut m = Mixer::default();
        let id = m.play(Playback { looped: true, fade_in: 0.05, ..request(&clip, Category::Marching) }).unwrap();
        render(&mut m, 1.0);
        assert!(m.position(id).is_some_and(|p| p < 0.1));
        m.stop(id, 0.1);
        assert!(!m.set_tone(id, Tone::default()));
        let tail = render(&mut m, 0.2);
        assert_eq!(m.voices(), 0);
        let jump = tail.windows(2).fold(0.0f32, |j, w| j.max((w[1][0] - w[0][0]).abs()));
        assert!(jump < 0.12, "clicks by {jump}");
    }

    #[test]
    fn only_what_is_sent_echoes() {
        let clip = tone(0.1);
        let after = |echo| {
            let mut m = Mixer::default();
            m.set_room(Room::MOUNTAIN);
            m.play(Playback { tone: Tone { echo, ..Tone::default() }, ..request(&clip, Category::Melee) });
            render(&mut m, 0.12);
            energy(&render(&mut m, 1.0)).0
        };
        assert!(after(0.0) < SILENCE);
        assert!(after(1.0) > 0.01);
    }

    /// The layers of a piece of music must stay together while some are silent.
    #[test]
    fn a_silent_loop_keeps_the_beat() {
        let clip = tone(0.7);
        let mut m = Mixer::default();
        let mut start = |gain| m.play(Playback { looped: true, tone: Tone { gain, ..Tone::default() }, ..request(&clip, Category::Music) });
        let (loud, silent) = (start(0.5).unwrap(), start(0.0).unwrap());
        render(&mut m, 5.0);
        assert!((m.position(loud).unwrap() - m.position(silent).unwrap()).abs() < 1e-4);
    }

    #[test]
    fn a_blast_pushes_only_the_background_back() {
        let mut d = Ducker::default();
        d.blast(1.0);
        assert!(d.gain(Channel::Music) < 0.6 && d.gain(Channel::Environment) < 0.6);
        assert_eq!((d.gain(Channel::Combat), d.gain(Channel::Voices)), (1.0, 1.0));
        d.update(1.3);
        assert_eq!(d.gain(Channel::Music), 1.0);
    }

    #[test]
    fn a_muted_bus_is_silent_and_a_delay_waits() {
        let clip = tone(0.5);
        let mut m = Mixer::default();
        m.set_bus(Channel::Combat, 0.0);
        m.play(request(&clip, Category::Melee));
        assert!(energy(&render(&mut m, 0.2)).0 < SILENCE);
        m.play(Playback { delay: 0.2, ..request(&clip, Category::Voice) });
        assert!(energy(&render(&mut m, 0.19)).0 < SILENCE);
        assert!(energy(&render(&mut m, 0.1)).0 > 0.0);
    }

    #[test]
    fn ducking_spares_the_message_and_wears_off() {
        let mut d = Ducker::default();
        d.duck(1.0, 2.0);
        for _ in 0..60 {
            d.update(1.0 / 60.0);
        }
        d.duck(0.3, 0.1); // lesser news meanwhile
        assert!((d.gain(Channel::Music) - 0.2).abs() < 0.01);
        assert_eq!(d.gain(Channel::Feedback), 1.0);
        for _ in 0..60 * 5 {
            d.update(1.0 / 60.0);
        }
        assert_eq!(d.gain(Channel::Music), 1.0);
    }
}
