//! The echo of the place. Every voice sends a share of itself here, and one
//! reverberation answers for all of them: eight delay lines that feed each
//! other, each turn a little softer and duller than the last.
use crate::mixer::{BLOCK, RATE};

/// What kind of place answers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Room {
    /// How loud the answer is.
    pub wet: f32,
    /// Seconds until it has died away (by 60 dB).
    pub seconds: f32,
    /// Everything above this frequency (Hz) is lost a little more with each turn.
    pub bright: f32,
    /// Seconds until the first answer: how far off the slopes or trees stand.
    pub distance: f32,
}

impl Room {
    /// Flat, open ground hardly answers.
    pub const OPEN: Room = Room { wet: 0.10, seconds: 0.9, bright: 2500.0, distance: 0.03 };
    /// Trunks scatter the sound at once, and leaves swallow it.
    pub const FOREST: Room = Room { wet: 0.32, seconds: 1.3, bright: 1800.0, distance: 0.012 };
    /// Slopes answer late and for long.
    pub const MOUNTAIN: Room = Room { wet: 0.42, seconds: 3.2, bright: 3200.0, distance: 0.14 };

    pub fn blend(self, other: Room, t: f32) -> Room {
        let t = t.clamp(0.0, 1.0);
        let mix = |a: f32, b: f32| a + (b - a) * t;
        Room {
            wet: mix(self.wet, other.wet),
            seconds: mix(self.seconds, other.seconds),
            bright: mix(self.bright, other.bright),
            distance: mix(self.distance, other.distance),
        }
    }
}

/// In frames; without common factors, or the echoes would fall together and ring.
const LINES: [usize; 8] = [1433, 1801, 2153, 2539, 2903, 3313, 3701, 4127];
/// Longest `Room::distance`, in frames.
const LONGEST: usize = RATE as usize / 4;
/// Seconds the place takes to change, as the camera moves.
const GLIDE: f32 = 1.5;

pub(crate) struct Reverb {
    lines: [Vec<f32>; 8],
    at: [usize; 8],
    low: [f32; 8],
    /// Holds the sound back for `Room::distance`.
    before: Vec<[f32; 2]>,
    before_at: usize,
    room: Room,
    target: Room,
}

impl Default for Reverb {
    fn default() -> Self {
        Reverb {
            lines: LINES.map(|n| vec![0.0; n]),
            at: [0; 8],
            low: [0.0; 8],
            before: vec![[0.0; 2]; LONGEST],
            before_at: 0,
            room: Room::OPEN,
            target: Room::OPEN,
        }
    }
}

impl Reverb {
    pub fn set(&mut self, room: Room) {
        self.target = room;
    }

    /// Adds the answer to `sent` to `out`.
    pub fn render(&mut self, sent: &[[f32; 2]; BLOCK], out: &mut [[f32; 2]; BLOCK]) {
        let from = self.room;
        self.room = from.blend(self.target, BLOCK as f32 / RATE as f32 / GLIDE);
        let room = self.room;
        let keep = LINES.map(|n| 10f32.powf(-3.0 * n as f32 / RATE as f32 / room.seconds.max(0.1)));
        let dull = 1.0 - (-std::f32::consts::TAU * room.bright / RATE as f32).exp();
        // Changing the distance slides the pitch of the echo a little, which nobody hears.
        let frames = |r: Room| (r.distance * RATE as f32).clamp(1.0, (LONGEST - 2) as f32);
        let (d0, d1) = (frames(from), frames(room));
        for (i, (s, o)) in sent.iter().zip(out.iter_mut()).enumerate() {
            let t = i as f32 / BLOCK as f32;
            self.before[self.before_at] = *s;
            let back = d0 + (d1 - d0) * t;
            let (whole, part) = (back as usize, back.fract());
            let a = self.before[(self.before_at + LONGEST - whole) % LONGEST];
            let b = self.before[(self.before_at + LONGEST - whole - 1) % LONGEST];
            self.before_at = (self.before_at + 1) % LONGEST;
            let input = [a[0] + (b[0] - a[0]) * part, a[1] + (b[1] - a[1]) * part];

            let mut x = [0.0f32; 8];
            for k in 0..8 {
                self.low[k] += dull * (self.lines[k][self.at[k]] - self.low[k]);
                x[k] = self.low[k] * keep[k];
            }
            let wet = from.wet + (room.wet - from.wet) * t;
            o[0] += (x[0] - x[2] + x[4] - x[6]) * wet * 0.7;
            o[1] += (x[1] - x[3] + x[5] - x[7]) * wet * 0.7;
            // A Householder reflection: loses nothing, and every line reaches every other.
            let all = x.iter().sum::<f32>() * 0.25;
            for k in 0..8 {
                // The tiny offset keeps a dying echo out of denormal numbers, which are slow.
                self.lines[k][self.at[k]] = input[k % 2] * 0.5 + x[k] - all + 1e-18;
                self.at[k] = (self.at[k] + 1) % LINES[k];
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The answer to a clap, in energy per tenth of a second.
    fn answer(room: Room, tenths: usize) -> Vec<f32> {
        let mut r = Reverb { room, target: room, ..Default::default() };
        let mut sent = [[0.0; 2]; BLOCK];
        sent[0] = [1.0, 1.0];
        let mut all = Vec::new();
        while all.len() < tenths * RATE as usize / 10 {
            let mut out = [[0.0; 2]; BLOCK];
            r.render(&sent, &mut out);
            sent = [[0.0; 2]; BLOCK];
            all.extend(out);
        }
        all.chunks(RATE as usize / 10).take(tenths).map(|c| c.iter().map(|s| s[0] * s[0] + s[1] * s[1]).sum()).collect()
    }

    #[test]
    fn mountains_answer_later_longer_and_louder_than_open_ground() {
        let (open, forest, mountain) = (answer(Room::OPEN, 40), answer(Room::FOREST, 40), answer(Room::MOUNTAIN, 40));
        let sum = |a: &[f32]| a.iter().sum::<f32>();
        assert!(sum(&mountain) > sum(&open) * 4.0 && sum(&forest) > sum(&open) * 4.0);
        assert!(mountain[0] < 1e-20, "the slopes are far");
        assert!(forest[0] > 1e-6);
        assert!(sum(&mountain[15..]) > sum(&forest[15..]) * 10.0);
    }

    #[test]
    fn the_echo_dies_away() {
        for room in [Room::OPEN, Room::FOREST, Room::MOUNTAIN] {
            let a = answer(room, 60);
            assert!(a.iter().all(|e| e.is_finite()));
            assert!(a[59] < a.iter().fold(0.0, |m: f32, e| m.max(*e)) * 1e-5, "{room:?} rings on: {}", a[59]);
        }
    }
}
