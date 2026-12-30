//! What the soldiers' shader knows about each man: a texel of four numbers.
//!
//! The mesh tag only says which texel is his. It never changes, so a man who
//! fights on the spot no longer makes Bevy extract and upload his whole mesh
//! instance again; the table goes to the graphics card in one piece.
use crate::soldier_model::{Figure, Stance, Wardrobe};
use crate::stage::hash01;
use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

/// Texels in a row of the table, as in `soldier_model.wesl`.
const WIDTH: u32 = 256;

/// Who stands out in a unit.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Rank {
    #[default]
    Ordinary,
    Veteran,
    /// Leads a part of the unit, in the best armour there is.
    Officer,
    /// Carries a banner on his back that is half as large again.
    Bearer,
}

impl Rank {
    /// The `k`th man of `of` in a unit on foot; `idx` is his number in the battle.
    pub fn of(idx: u32, k: usize, of: usize) -> Rank {
        // Units are drawn up rank by rank, so these stand well inside the line.
        let every = |n: usize, from: usize| k % n == from.min(of / 2);
        match () {
            _ if every(60, 12) => Rank::Bearer,
            _ if every(40, 5) => Rank::Officer,
            _ if hash01(idx, 22) < 0.20 => Rank::Veteran,
            _ => Rank::Ordinary,
        }
    }
}

/// What does not change about a man.
#[derive(Clone, Copy, Debug, Default)]
pub struct Person {
    /// Decides his face, his gear and how his flag flutters.
    pub seed: u16,
    pub side: u8,
    pub variant: u8,
    pub rank: Rank,
    pub mounted: bool,
    /// Man and horse have parted. Only one of them is drawn: the horse, or
    /// the man if he is dying.
    pub parted: bool,
    /// See [`Person::kit`]: with everything on his head, and without.
    kits: [u8; 2],
}

/// Optional pieces of the models, numbered as in `soldiers.py`. Those below
/// `BEARD` and above `SURCOAT` go on the head, one at a time.
mod piece {
    // Of samurai: crests.
    pub const HORNS: u8 = 1;
    pub const CRESCENT: u8 = 2;
    pub const DISC: u8 = 3;
    pub const ANTLERS: u8 = 4;
    pub const TALL: u8 = 5;
    // Of ashigaru; monks have the band, too.
    pub const HAT: u8 = 1;
    pub const BAND: u8 = 2;
    pub const CAP: u8 = 3;
    pub const COWL: u8 = 11;
    // Of anybody.
    pub const BEARD: u8 = 7;
    pub const CAPE: u8 = 8;
    pub const MASK: u8 = 9;
    pub const SURCOAT: u8 = 10;
}

/// The rolls that `coat_of` in `soldier_model.wesl` makes a white horse of.
const WHITE: std::ops::Range<u32> = 55..57;

/// `roll(seed, 13)` in `soldier_model.wesl`, which decides the coat.
fn coat_roll(seed: u16) -> u32 {
    (seed as u32 + 1).wrapping_mul(27u32.wrapping_mul(0x9E37_79B1)) >> 20 & 63
}

impl Person {
    /// `capes`: whether straw capes are out.
    pub fn new(idx: u32, side: u8, variant: usize, rank: Rank, figure: Figure, capes: bool) -> Person {
        let kits = [false, true].map(|hatless| Person::kit(idx, rank, figure.wardrobe(), capes, hatless));
        let seed = (hash01(idx, 23) * 65535.0) as u16;
        // The general rides a white horse, as on his card.
        let seed = if figure == Figure::General {
            (0..=u16::MAX).map(|k| seed.wrapping_add(k)).find(|&s| WHITE.contains(&coat_roll(s))).unwrap_or(seed)
        } else {
            seed
        };
        Person { seed, side, variant: variant as u8 & 3, rank, mounted: figure.mounted(), parted: false, kits }
    }

    /// Bits 0-3: the piece on his head, 0 for a bare helmet. 4-7: beard, straw
    /// cape, iron mask, surcoat.
    fn kit(idx: u32, rank: Rank, wardrobe: Wardrobe, capes: bool, hatless: bool) -> u8 {
        use piece::*;
        let veteran = rank == Rank::Veteran;
        let officer = rank == Rank::Officer;
        let chance = |salt, odds| hash01(idx, salt) < odds;
        // The first piece whose share the roll falls in.
        let r = hash01(idx, 40);
        let one_of = |shares: &[(f32, u8)], other| shares.iter().find(|s| r < s.0).map_or(other, |s| s.1);
        let head = match wardrobe {
            Wardrobe::Own => 0,
            Wardrobe::Monk => one_of(&[(0.23, BAND)], COWL),
            // Whoever lost his hat has the band he wore below.
            Wardrobe::Ashigaru if hatless => BAND,
            Wardrobe::Ashigaru => one_of(&[(0.14, BAND), (if veteran { 0.69 } else { 0.27 }, CAP)], HAT),
            // Crests break off.
            Wardrobe::Samurai if hatless => 0,
            // Who leads must be seen.
            Wardrobe::Samurai if officer => one_of(&[(0.25, ANTLERS)], HORNS),
            Wardrobe::Samurai => one_of(&[(0.34, HORNS), (0.53, CRESCENT), (0.69, DISC), (0.77, ANTLERS), (0.83, TALL)], 0),
        };
        let on = |piece: u8, worn: bool| (worn as u8) << (piece - 3);
        head | on(BEARD, wardrobe != Wardrobe::Monk && chance(41, if veteran { 0.62 } else { 0.31 }))
            | on(CAPE, capes && !officer && chance(42, 0.62))
            | on(MASK, chance(43, 0.59))
            | on(SURCOAT, officer || veteran && chance(44, 0.34))
    }
}

/// How a man holds himself, on top of what his clip does.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bearing {
    /// Metres the ground rises per metre to his right, and ahead of him.
    pub slope: Vec2,
    /// Radians he turns his head to the left.
    pub look: f32,
    /// Radians he leans forward; riders sit as their clips say.
    pub lean: f32,
    /// Near enough to the camera for scratches and swaying cloth to show.
    pub close: bool,
}

/// What happened to a man since the last frame.
#[derive(Clone, Copy, Debug, Default)]
pub struct Strain {
    /// Health left, 0 to 1.
    pub health: f32,
    /// Blows of his that drew blood so far.
    pub wounds_dealt: u32,
    pub moved: f32,
    /// Knocked off his feet.
    pub floored: bool,
    /// Up to his knees in water.
    pub wading: bool,
    /// It rains, or the ground is mud.
    pub wet: bool,
    pub cavalry: bool,
}

/// What a battle has done to a man, each 0 to 1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Wear {
    /// His own blood, and that of others.
    pub blood: f32,
    pub spatter: f32,
    pub dust: f32,
    /// Water in his clothes, from the knees down.
    pub soaked: f32,
    /// Dents and scratches in his armour.
    pub dents: f32,
    /// How hot his horse has run: sweat, then foam.
    pub lather: f32,
    pub hatless: bool,
    /// The pole on his back is broken.
    pub flag_broken: bool,
    health: f32,
    dealt: u32,
    down: bool,
    begun: bool,
}

/// Metres of marching that cover a man in dust.
const DUSTY_AFTER: f32 = 900.0;
/// The same in the rain for a horse, which the mud flies up to.
const MUDDY_AFTER: f32 = 350.0;
/// Seconds of galloping that cover a horse in foam, and of rest that dry it.
const BLOWN_AFTER: f32 = 75.0;
const COOL_AFTER: f32 = 200.0;
/// m/s above which a horse sweats.
const EFFORT: f32 = 5.0;
/// Seconds that clothes take to dry.
const DRY_AFTER: f32 = 150.0;

impl Wear {
    /// A man who has been through a share of a battle before this one.
    pub fn begin(idx: u32, worn: f32) -> Wear {
        let much = |salt| worn * (0.3 + 0.9 * hash01(idx, salt)).min(1.0);
        Wear {
            blood: if hash01(idx, 32) < 0.6 { much(33) } else { 0.0 },
            spatter: much(34),
            dust: much(35),
            dents: much(36),
            lather: much(39),
            hatless: hash01(idx, 37) < 0.35 * worn,
            flag_broken: hash01(idx, 38) < 0.30 * worn,
            ..default()
        }
    }

    pub fn advance(&mut self, idx: u32, s: Strain, dt: f32) {
        if !self.begun {
            *self = Wear { begun: true, health: s.health, dealt: s.wounds_dealt, ..*self };
        }
        let chance = |salt: u32, odds: f32| hash01(idx.wrapping_add((s.health * 997.0) as u32).wrapping_mul(31), salt) < odds;
        let lost = (self.health - s.health).max(0.0);
        if lost > 0.005 {
            self.blood = (self.blood + 0.18 + lost * 0.9).min(1.0);
            self.dents = (self.dents + 0.10 + lost * 0.6).min(1.0);
            // A heavy blow may take the hat, or the pole.
            self.hatless |= chance(24, 0.10 + 0.35 * lost);
            self.flag_broken |= chance(25, 0.07 + 0.25 * lost);
        }
        self.health = s.health;
        if s.wounds_dealt > self.dealt {
            self.spatter = (self.spatter + 0.16 * (s.wounds_dealt - self.dealt) as f32).min(1.0);
            self.dents = (self.dents + 0.02).min(1.0);
        }
        self.dealt = s.wounds_dealt;
        if s.floored && !self.down {
            self.dust = (self.dust + 0.45).min(1.0);
            self.dents = (self.dents + 0.12).min(1.0);
            self.hatless |= chance(26, 0.40);
            self.flag_broken |= chance(27, 0.45) && !s.cavalry;
        }
        self.down = s.floored;
        self.dust = (self.dust + s.moved / if s.wet && s.cavalry { MUDDY_AFTER } else { DUSTY_AFTER }).min(1.0);
        if s.cavalry && s.moved > EFFORT * dt {
            self.lather = (self.lather + dt / BLOWN_AFTER).min(1.0);
        } else {
            self.lather = (self.lather - dt / COOL_AFTER).max(0.0);
        }
        if s.wading {
            self.soaked = (self.soaked + dt * 0.8).min(1.0);
            // Water takes the dirt off.
            self.dust = (self.dust - dt * 0.05).max(0.0);
        } else if !s.wet {
            self.soaked = (self.soaked - dt / DRY_AFTER).max(0.0);
        }
    }

    /// The same for a horse that runs on without its rider.
    pub fn run_on(&mut self, moved: f32, wet: bool, dt: f32) {
        let s = Strain { health: self.health, wounds_dealt: self.dealt, moved, wet, cavalry: true, ..default() };
        self.advance(0, s, dt);
    }

    /// He is dead: whatever killed him bleeds.
    pub fn fall(&mut self, idx: u32) {
        if self.health > 0.0 || !self.begun {
            self.blood = self.blood.max(0.55 + 0.45 * hash01(idx, 28));
            self.hatless |= hash01(idx, 29) < 0.35;
            self.flag_broken |= hash01(idx, 30) < 0.30;
            (self.health, self.begun) = (0.0, true);
        }
    }
}

/// The table, one for the battle that is shown.
#[derive(Resource, Default)]
pub struct Roster {
    image: Handle<Image>,
    men: Vec<[u32; 4]>,
    changed: bool,
    /// How worn everybody is from the start, 0 to 1; for pictures.
    pub worn: f32,
}

impl Roster {
    /// Room for `men`. The materials need a new image: they would hold on to an
    /// old one of another size.
    pub fn begin(&mut self, men: usize, images: &mut Assets<Image>) -> Handle<Image> {
        let extent = Extent3d { width: WIDTH, height: (men as u32).div_ceil(WIDTH).max(1), depth_or_array_layers: 1 };
        let men = vec![[0; 4]; (extent.width * extent.height) as usize];
        let data = vec![0; men.len() * 16];
        let image = Image::new(extent, TextureDimension::D2, data, TextureFormat::Rgba32Uint, RenderAssetUsages::default());
        *self = Roster { image: images.add(image), men, changed: true, worn: self.worn };
        self.image.clone()
    }

    pub fn set(&mut self, i: usize, stance: Stance, who: Person, bearing: Bearing, wear: Wear) {
        let texel = pack(stance, who, bearing, wear);
        if let Some(old) = self.men.get_mut(i).filter(|old| **old != texel) {
            *old = texel;
            self.changed = true;
        }
    }

    /// Sends the table on its way, if anything in it is new.
    pub fn upload(&mut self, images: &mut Assets<Image>) {
        if !std::mem::take(&mut self.changed) {
            return;
        }
        let Some(mut image) = images.get_mut(&self.image) else { return };
        let Some(data) = image.data.as_mut() else { return };
        for (to, from) in data.as_chunks_mut::<4>().0.iter_mut().zip(self.men.iter().flatten()) {
            *to = from.to_le_bytes();
        }
    }
}

/// `-most..=most` in eight bits.
fn signed(v: f32, most: f32) -> u32 {
    ((v / most).clamp(-1.0, 1.0) * 127.0).round() as i32 as u32 & 0xff
}

fn share(v: f32, steps: u32) -> u32 {
    (v.clamp(0.0, 1.0) * steps as f32).round() as u32
}

/// The steepest slope that feet adapt to, and the furthest a head turns and a
/// back bends; as in `soldier_model.wesl`.
pub const STEEPEST: f32 = 0.7;
pub const LOOK: f32 = 1.2;
pub const LEAN: f32 = 0.5;

/// x: his stance, see [`Stance`]. y: bits 0-15 seed, 16 side, 17-18 variant,
/// 19-20 rank, 21 man and horse have parted, 22 broken flag, 23 close, 24-31 how soaked he is.
/// z: slope to the right, slope ahead, look, lean or the sweat of his horse. w: six bits each of blood,
/// spatter, dust and dents, then what he wears, see [`Person::kit`].
fn pack(stance: Stance, who: Person, b: Bearing, w: Wear) -> [u32; 4] {
    [
        stance.0,
        who.seed as u32
            | (who.side as u32 & 1) << 16
            | (who.variant as u32 & 3) << 17
            | (who.rank as u32) << 19
            | (who.parted as u32) << 21
            | (w.flag_broken as u32) << 22
            | (b.close as u32) << 23
            | share(w.soaked, 255) << 24,
        signed(b.slope.x, STEEPEST)
            | signed(b.slope.y, STEEPEST) << 8
            | signed(b.look, LOOK) << 16
            | if who.mounted { signed(w.lather, 1.0) } else { signed(b.lean, LEAN) } << 24,
        share(w.blood, 63)
            | share(w.spatter, 63) << 6
            | share(w.dust, 63) << 12
            | share(w.dents, 63) << 18
            | (who.kits[w.hatless as usize] as u32) << 24,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 60.0;

    #[test]
    fn the_table_has_a_texel_for_everyone() {
        let mut images = Assets::<Image>::default();
        let mut roster = Roster::default();
        let handle = roster.begin(300, &mut images);
        roster.set(
            299,
            Stance(7),
            Person { seed: 9, side: 1, variant: 2, rank: Rank::Officer, ..default() },
            Bearing::default(),
            Wear::default(),
        );
        roster.upload(&mut images);
        let image = images.get(&handle).unwrap();
        assert_eq!(image.size(), UVec2::new(WIDTH, 2));
        let data = image.data.as_ref().unwrap();
        let word = |k: usize| u32::from_le_bytes(data[299 * 16 + k * 4..][..4].try_into().unwrap());
        assert_eq!([word(0), word(1)], [7, 9 | 1 << 16 | 2 << 17 | 2 << 19]);
        assert!(!roster.changed);
        // Out of range is nobody.
        roster.set(5000, Stance(1), Person::default(), Bearing::default(), Wear::default());
        assert!(!roster.changed);
    }

    #[test]
    fn everybody_is_dressed_for_his_rank() {
        let of = |figure, rank, hatless: bool| (0..500).map(move |idx| Person::new(idx, 0, 0, rank, figure, false).kits[hatless as usize]);
        let head = |kit: u8| kit & 15;
        let surcoat = |kit: u8| kit >> 7 == 1;
        let share = |n: usize| n as f32 / 500.0;
        assert!(of(Figure::YariSamurai, Rank::Officer, false).all(|k| matches!(head(k), piece::HORNS | piece::ANTLERS) && surcoat(k)));
        assert!(!of(Figure::YariSamurai, Rank::Ordinary, false).any(surcoat));
        assert!(of(Figure::YariSamurai, Rank::Ordinary, true).all(|k| head(k) == 0));
        assert!(of(Figure::YariAshigaru, Rank::Ordinary, true).all(|k| head(k) == piece::BAND));
        let hats = share(of(Figure::YariAshigaru, Rank::Ordinary, false).filter(|&k| head(k) == piece::HAT).count());
        assert!((0.62..0.84).contains(&hats), "{hats}");
        assert!(of(Figure::NaginataMonk, Rank::Ordinary, false).all(|k| matches!(head(k), piece::COWL | piece::BAND) && k >> 4 & 1 == 0));
        // Straw capes only when they are out.
        let capes =
            |out| (0..500).filter(|&idx| Person::new(idx, 0, 0, Rank::Ordinary, Figure::YariAshigaru, out).kits[0] >> 5 & 1 == 1).count();
        assert!(capes(false) == 0 && (200..400).contains(&capes(true)));
    }

    #[test]
    fn generals_ride_white_horses() {
        let horses = |figure| (0..300).map(move |idx| coat_roll(Person::new(idx, 0, 0, Rank::Ordinary, figure, false).seed));
        assert!(horses(Figure::General).all(|r| WHITE.contains(&r)));
        assert!(horses(Figure::Hatamoto).filter(|r| WHITE.contains(r)).count() < 30);
        // The shader must agree on what a roll means.
        let shader = include_str!("soldier_model.wesl");
        assert!(shader.contains("return (((seed + 1u) * ((salt * 2u + 1u) * 0x9E3779B1u)) >> 20u) & 63u;"));
        assert!(shader.contains("let horse = roll(man, 13u);"));
        let (before, white) = shader.split_once("if roll < 57u { return Coat(vec3(0.600,").expect("the white coat");
        assert!(before.trim_end().ends_with('}') && before.contains("if roll < 55u {") && !white.is_empty());
    }

    #[test]
    fn numbers_below_zero_survive_eight_bits() {
        let back = |v: u32| (v as u8 as i8) as f32 / 127.0;
        for v in [-1.0, -0.5, 0.0, 0.25, 1.0, 3.0] {
            assert!((back(signed(v, 1.0)) - f32::clamp(v, -1.0, 1.0)).abs() < 0.005, "{v}");
        }
    }

    #[test]
    fn units_have_leaders_and_bearers() {
        for of in [12, 40, 80, 120, 160] {
            let ranks: Vec<_> = (0..of).map(|k| Rank::of(k as u32, k, of)).collect();
            let count = |r| ranks.iter().filter(|&&x| x == r).count();
            assert!((1..=4).contains(&count(Rank::Officer)), "{} officers of {of}", count(Rank::Officer));
            assert!((1..=3).contains(&count(Rank::Bearer)), "{} bearers of {of}", count(Rank::Bearer));
            assert!(2 * count(Rank::Ordinary) >= of, "{ranks:?}");
        }
    }

    #[test]
    fn a_battle_leaves_its_marks() {
        let calm = Strain { health: 1.0, ..default() };
        let mut w = Wear::default();
        w.advance(3, calm, DT);
        w.advance(3, calm, DT);
        assert_eq!((w.blood, w.spatter, w.dents, w.hatless), (0.0, 0.0, 0.0, false));
        w.advance(3, Strain { health: 0.6, ..calm }, DT);
        let hurt = w.blood;
        assert!(hurt > 0.3 && w.dents > 0.0);
        w.advance(3, Strain { health: 0.6, wounds_dealt: 2, moved: 90.0, ..calm }, DT);
        assert!(w.blood == hurt && w.spatter > 0.2 && w.dust > 0.05, "{w:?}");
        for _ in 0..120 {
            w.advance(3, Strain { health: 0.6, wounds_dealt: 2, wading: true, ..calm }, DT);
        }
        assert!(w.soaked == 1.0 && w.dust < 0.05);
        w.fall(3);
        assert!(w.blood >= 0.55);
    }

    #[test]
    fn horses_sweat_when_they_run_and_dry_when_they_rest() {
        let ride = |w: &mut Wear, speed: f32, seconds: u32, wet: bool| {
            let s = Strain { health: 1.0, moved: speed * DT, cavalry: true, wet, ..default() };
            (0..seconds * 60).for_each(|_| w.advance(3, s, DT));
        };
        let mut w = Wear::default();
        ride(&mut w, 2.5, 30, false);
        assert_eq!(w.lather, 0.0, "not at a walk");
        ride(&mut w, 9.0, 40, false);
        let (hot, dry) = (w.lather, w.dust);
        assert!((0.4..0.7).contains(&hot), "{hot}");
        ride(&mut w, 0.0, 60, false);
        assert!(w.lather < hot - 0.2);
        let mut muddy = Wear::default();
        ride(&mut muddy, 9.0, 40, true);
        assert!(muddy.dust > dry);
        // Only riders have a horse; the others lean.
        let man = |mounted| Person { mounted, ..default() };
        let bearing = Bearing { lean: LEAN, ..default() };
        assert_eq!(pack(Stance(0), man(false), bearing, w)[2] >> 24, 127);
        assert!(pack(Stance(0), man(true), bearing, Wear::default())[2] >> 24 == 0);
    }

    #[test]
    fn a_horse_alone_is_marked_and_not_wounded_again() {
        let who = Person { seed: 0xffff, side: 1, variant: 3, mounted: true, ..default() };
        let pack = |parted| pack(Stance(0), Person { parted, ..who }, Bearing::default(), Wear::default())[1];
        assert_eq!(pack(true) ^ pack(false), 1 << 21);
        let mut w = Wear::default();
        w.advance(3, Strain { health: 0.4, cavalry: true, ..default() }, DT);
        w.fall(3);
        let before = w;
        (0..600).for_each(|_| w.run_on(10.0 * DT, false, DT));
        assert!(w.blood == before.blood && w.dents == before.dents && w.lather > before.lather, "{w:?}");
    }

    #[test]
    fn hats_and_flags_go_now_and_then() {
        let after_a_fall = |idx| {
            let mut w = Wear::default();
            w.advance(idx, Strain { health: 1.0, ..default() }, DT);
            w.advance(idx, Strain { health: 0.8, floored: true, ..default() }, DT);
            w
        };
        let men: Vec<_> = (0..400).map(after_a_fall).collect();
        let hats = men.iter().filter(|w| w.hatless).count();
        let flags = men.iter().filter(|w| w.flag_broken).count();
        assert!((120..280).contains(&hats) && (120..280).contains(&flags), "{hats} hats and {flags} flags of 400");
    }
}
