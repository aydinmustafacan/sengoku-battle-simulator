//! Battle audio. All sounds are synthesised at startup (no asset files):
//! steel clashes, matchlock reports, bow releases, hoof thunder, taiko war
//! drums and the horagai conch horn. Volume falls off with distance from
//! the camera focus.
use bevy::audio::{AudioSource, PlaybackMode, Volume};
use bevy::prelude::*;
use game_core::args::CliArgs;
use game_core::camera::Cam2d;
use game_core::camera::CamRig;
use game_core::session::*;
use game_core::state::*;
use rand::{RngExt, SeedableRng};
use rand_chacha::ChaCha8Rng;
use sim_core::*;
use std::sync::Arc;

const RATE: u32 = 22050;

pub struct AudioFxPlugin;

#[derive(Resource)]
struct Sounds {
    clash: Vec<Handle<AudioSource>>,
    gun: Handle<AudioSource>,
    bow: Handle<AudioSource>,
    thud: Handle<AudioSource>,
    hooves: Handle<AudioSource>,
    drum: Handle<AudioSource>,
    horn: Handle<AudioSource>,
    cry: Handle<AudioSource>,
}

#[derive(Resource)]
struct AudioState {
    cooldowns: [f32; 8],
    drum_timer: f32,
    last_phase: Phase,
    rng: ChaCha8Rng,
}

#[derive(Component)]
struct Sfx;

impl Plugin for AudioFxPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, make_sounds)
            .insert_resource(AudioState {
                cooldowns: [0.0; 8],
                drum_timer: 0.0,
                last_phase: Phase::Deployment,
                rng: ChaCha8Rng::seed_from_u64(5),
            })
            .add_systems(OnEnter(AppState::Battle), |mut s: ResMut<AudioState>| s.last_phase = Phase::Deployment)
            .add_systems(
                Update,
                play_battle_sounds
                    .after(game_core::session::SimSet)
                    .run_if(in_state(AppState::Battle))
                    .run_if(|cli: Res<CliArgs>| !cli.has("--mute")),
            );
    }
}

fn wav(samples: &[f32]) -> AudioSource {
    let mut b = Vec::with_capacity(44 + samples.len() * 2);
    let data_len = (samples.len() * 2) as u32;
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + data_len).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&RATE.to_le_bytes());
    b.extend_from_slice(&(RATE * 2).to_le_bytes());
    b.extend_from_slice(&2u16.to_le_bytes());
    b.extend_from_slice(&16u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&data_len.to_le_bytes());
    for s in samples {
        b.extend_from_slice(&((s.clamp(-1.0, 1.0) * 32000.0) as i16).to_le_bytes());
    }
    AudioSource { bytes: Arc::from(b.into_boxed_slice()) }
}

struct Synth {
    rng: ChaCha8Rng,
}

impl Synth {
    fn noise(&mut self) -> f32 {
        self.rng.random::<f32>() * 2.0 - 1.0
    }
    fn len(secs: f32) -> usize {
        (secs * RATE as f32) as usize
    }
    fn clash(&mut self, base: f32) -> Vec<f32> {
        let n = Self::len(0.35);
        let partials = [1.0, 2.76, 5.40, 8.93];
        (0..n)
            .map(|i| {
                let t = i as f32 / RATE as f32;
                let ring: f32 = partials
                    .iter()
                    .enumerate()
                    .map(|(k, p)| (t * base * p * std::f32::consts::TAU).sin() * (-t * (9.0 + k as f32 * 6.0)).exp() / (k + 1) as f32)
                    .sum();
                let hit = self.noise() * (-t * 90.0).exp();
                (ring * 0.5 + hit * 0.6) * 0.8
            })
            .collect()
    }
    fn gun(&mut self) -> Vec<f32> {
        let n = Self::len(0.6);
        let mut lp = 0.0;
        (0..n)
            .map(|i| {
                let t = i as f32 / RATE as f32;
                lp += (self.noise() - lp) * 0.35;
                let crack = self.noise() * (-t * 60.0).exp();
                let boom = (t * 70.0 * std::f32::consts::TAU).sin() * (-t * 9.0).exp();
                (crack * 0.7 + lp * (-t * 7.0).exp() * 1.2 + boom * 0.6).clamp(-1.0, 1.0)
            })
            .collect()
    }
    fn bow(&mut self) -> Vec<f32> {
        let n = Self::len(0.18);
        let mut lp = 0.0;
        (0..n)
            .map(|i| {
                let t = i as f32 / RATE as f32;
                lp += (self.noise() - lp) * 0.15;
                let twang = (t * 180.0 * std::f32::consts::TAU).sin() * (-t * 40.0).exp();
                twang * 0.5 + lp * (-t * 25.0).exp() * 0.9
            })
            .collect()
    }
    fn thud(&mut self) -> Vec<f32> {
        let n = Self::len(0.2);
        (0..n)
            .map(|i| {
                let t = i as f32 / RATE as f32;
                (t * 90.0 * std::f32::consts::TAU).sin() * (-t * 30.0).exp() * 0.8 + self.noise() * (-t * 80.0).exp() * 0.3
            })
            .collect()
    }
    fn hooves(&mut self) -> Vec<f32> {
        let n = Self::len(1.4);
        let mut lp = 0.0;
        let mut beats = Vec::new();
        let mut t = 0.0;
        while t < 1.4 {
            beats.push(t);
            t += 0.06 + self.rng.random::<f32>() * 0.09;
        }
        (0..n)
            .map(|i| {
                let t = i as f32 / RATE as f32;
                lp += (self.noise() - lp) * 0.08;
                let env: f32 = beats.iter().map(|b| if t >= *b { (-(t - b) * 40.0).exp() } else { 0.0 }).sum();
                let fade = (1.0 - t / 1.4).max(0.0) * (t * 8.0).min(1.0);
                (lp * env * 2.5 + (t * 55.0 * std::f32::consts::TAU).sin() * env * 0.3) * fade
            })
            .collect()
    }
    fn drum(&mut self) -> Vec<f32> {
        let n = Self::len(1.0);
        let mut phase = 0.0f32;
        (0..n)
            .map(|i| {
                let t = i as f32 / RATE as f32;
                let f = 52.0 + 40.0 * (-t * 12.0).exp();
                phase += f / RATE as f32 * std::f32::consts::TAU;
                phase.sin() * (-t * 4.0).exp() * 0.95 + self.noise() * (-t * 50.0).exp() * 0.25
            })
            .collect()
    }
    fn horn(&mut self) -> Vec<f32> {
        let n = Self::len(2.4);
        (0..n)
            .map(|i| {
                let t = i as f32 / RATE as f32;
                let vib = 1.0 + 0.012 * (t * 5.5 * std::f32::consts::TAU).sin();
                let bend = 1.0 - 0.06 * (-t * 3.0).exp();
                let f = 196.0 * vib * bend;
                let p = t * f * std::f32::consts::TAU;
                let tone = p.sin() + 0.5 * (2.0 * p).sin() + 0.3 * (3.0 * p).sin() + 0.15 * (4.0 * p).sin();
                let env = (t * 4.0).min(1.0) * (1.0 - ((t - 1.9) / 0.5).clamp(0.0, 1.0));
                tone * env * 0.4 + self.noise() * env * 0.03
            })
            .collect()
    }
    fn cry(&mut self) -> Vec<f32> {
        let n = Self::len(0.7);
        let mut lp = 0.0;
        (0..n)
            .map(|i| {
                let t = i as f32 / RATE as f32;
                // Many voices: band-limited noise with a rising-falling envelope.
                lp += (self.noise() - lp) * 0.25;
                let voice = (t * 260.0 * std::f32::consts::TAU).sin().signum() * 0.15;
                let env = (t * 6.0).min(1.0) * (1.0 - t / 0.7);
                (lp * 1.3 + voice * lp.abs()) * env
            })
            .collect()
    }
}

fn make_sounds(mut commands: Commands, mut assets: ResMut<Assets<AudioSource>>) {
    let mut s = Synth { rng: ChaCha8Rng::seed_from_u64(11) };
    let clash = [1450.0, 1720.0, 2050.0].iter().map(|f| assets.add(wav(&s.clash(*f)))).collect();
    commands.insert_resource(Sounds {
        clash,
        gun: assets.add(wav(&s.gun())),
        bow: assets.add(wav(&s.bow())),
        thud: assets.add(wav(&s.thud())),
        hooves: assets.add(wav(&s.hooves())),
        drum: assets.add(wav(&s.drum())),
        horn: assets.add(wav(&s.horn())),
        cry: assets.add(wav(&s.cry())),
    });
}

fn play_battle_sounds(
    mut commands: Commands,
    time: Res<Time>,
    sounds: Option<Res<Sounds>>,
    mut st: ResMut<AudioState>,
    session: Res<BattleSession>,
    clock: Res<SimClock>,
    mode: Res<State<ViewMode>>,
    cam2: Res<Cam2d>,
    rig: Res<CamRig>,
    playing: Query<(), With<Sfx>>,
) {
    let Some(sounds) = sounds else { return };
    let dt = time.delta_secs();
    for c in st.cooldowns.iter_mut() {
        *c -= dt;
    }
    let (focus, zoom) = match mode.get() {
        ViewMode::TwoD => (cam2.center, cam2.scale * 900.0),
        ViewMode::ThreeD => (rig.focus, rig.dist),
    };
    let hearing = 120.0 + zoom * 1.2;
    let mut active = playing.iter().count();
    let mut play =
        |commands: &mut Commands, st: &mut AudioState, h: &Handle<AudioSource>, slot: usize, cd: f32, pos: Option<Vec2>, vol: f32| {
            if st.cooldowns[slot] > 0.0 || active >= 28 {
                return;
            }
            let att = match pos {
                Some(p) => (1.0 - p.distance(focus) / hearing).clamp(0.0, 1.0).powf(1.5),
                None => 1.0,
            };
            if att < 0.03 {
                return;
            }
            st.cooldowns[slot] = cd;
            active += 1;
            let speed = 0.9 + st.rng.random::<f32>() * 0.2;
            commands.spawn((
                AudioPlayer(h.clone()),
                PlaybackSettings { mode: PlaybackMode::Despawn, volume: Volume::Linear(vol * att), speed, ..default() },
                Sfx,
                DespawnOnExit(AppState::Battle),
            ));
        };

    let b = &session.battle;
    if st.last_phase == Phase::Deployment && b.phase == Phase::Battle {
        play(&mut commands, &mut st, &sounds.horn, 6, 3.0, None, 0.6);
    }
    st.last_phase = b.phase;
    for e in &session.frame_events {
        match *e {
            BattleEvent::MeleeHit { pos } => {
                let k = st.rng.random_range(0..sounds.clash.len());
                let h = sounds.clash[k].clone();
                play(&mut commands, &mut st, &h, 0, 0.07, Some(pos), 0.35);
            }
            BattleEvent::Fired { pos, kind: MissileKind::Bullet, .. } => play(&mut commands, &mut st, &sounds.gun, 1, 0.12, Some(pos), 0.7),
            BattleEvent::Fired { pos, kind: MissileKind::Arrow, .. } => play(&mut commands, &mut st, &sounds.bow, 2, 0.15, Some(pos), 0.4),
            BattleEvent::Impact { pos, .. } => play(&mut commands, &mut st, &sounds.thud, 3, 0.1, Some(pos), 0.25),
            BattleEvent::Charge { pos, .. } => {
                play(&mut commands, &mut st, &sounds.hooves, 4, 0.8, Some(pos), 0.6);
                play(&mut commands, &mut st, &sounds.cry, 5, 1.0, Some(pos), 0.35);
            }
            BattleEvent::Routed { unit } if b.units[unit as usize].side != session.player => {
                play(&mut commands, &mut st, &sounds.horn, 6, 6.0, None, 0.35);
            }
            BattleEvent::GeneralKilled { .. } => play(&mut commands, &mut st, &sounds.horn, 6, 4.0, None, 0.5),
            _ => {}
        }
    }
    // War drums keep time while the armies manoeuvre and fight.
    if b.phase == Phase::Battle && !clock.paused {
        st.drum_timer -= dt * clock.speed.min(2.0);
        if st.drum_timer <= 0.0 {
            st.drum_timer = 2.4;
            let any_moving = b.units.iter().any(|u| u.alive > 0 && (u.marching || u.in_melee));
            if any_moving {
                play(&mut commands, &mut st, &sounds.drum, 7, 0.5, None, 0.22);
            }
        }
        // Galloping cavalry nearby.
        for u in b.units.iter().filter(|u| u.alive > 0 && u.marching && u.run) {
            if b.defs.defs[u.def].class.is_cavalry() {
                play(&mut commands, &mut st, &sounds.hooves, 4, 1.2, Some(u.centroid), 0.4);
                break;
            }
        }
    }
}
