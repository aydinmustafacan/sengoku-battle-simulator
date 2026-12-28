//! Castles: their ground, getting into them and holding them.
use sim_core::mapgen::{CastleDef, Facing, GateDef, KeepDef, Tier};
use sim_core::*;

/// Two storeys on a bare field, `wall` metres high each.
fn castle(wall: f32) -> MapDef {
    let mut m = MapDef::test_field();
    (m.noise_amp, m.hills, m.forests) = (0.0, vec![], vec![]);
    m.castle = Some(CastleDef {
        name: "Test".into(),
        tiers: vec![
            Tier {
                x: 320.0,
                y: 520.0,
                w: 160.0,
                h: 160.0,
                wall,
                gates: vec![GateDef { side: Facing::South, at: 400.0 }],
                towers: mapgen::Corner::ALL.to_vec(),
            },
            Tier { x: 360.0, y: 572.0, w: 80.0, h: 80.0, wall, gates: vec![GateDef { side: Facing::South, at: 400.0 }], towers: vec![] },
        ],
        keep: KeepDef { x: 402.0, y: 630.0, storeys: 3 },
        barricades: vec![vec![(384.0, 550.0), (416.0, 550.0)]],
    });
    m
}

fn siege(map: MapDef, ours: &[&str], theirs: &[&str], weather: Weather) -> Battle {
    let army = |units: &[&str]| ArmySetup {
        name: "army".into(),
        color: [1.0, 0.0, 0.0],
        units: units.iter().map(|u| u.to_string()).collect(),
        no_general: true,
    };
    let setup = BattleSetup {
        map,
        armies: [army(ours), army(theirs)],
        seed: 5,
        weather,
        time_of_day: TimeOfDay::Day,
        time_limit_s: 0.0,
        attacker: Some(0),
    };
    let mut b = Battle::new(setup, DefLibrary::builtin());
    b.issue(0, Command::StartBattle).unwrap();
    b
}

fn state(b: &Battle) -> &Castle {
    b.terrain.castle.as_ref().unwrap()
}

fn find(b: &Battle, kind: PieceKind, tier: u8) -> u16 {
    state(b).pieces.iter().position(|p| p.kind == kind && p.tier == tier).unwrap() as u16
}

fn men(b: &Battle, unit: UnitId) -> impl Iterator<Item = &Soldier> {
    b.soldiers.iter().filter(move |s| s.unit == unit && s.alive())
}

/// Puts the enemy where he can't interfere.
fn out_of_the_way(b: &mut Battle, unit: UnitId) {
    b.teleport_unit(unit, Vec2::new(60.0, 760.0), Vec2::NEG_Y);
}

fn at_level(b: &Battle, unit: UnitId, level: u8) -> usize {
    men(b, unit).filter(|s| b.terrain.level_at(s.pos) >= level).count()
}

/// Every man stands where one can stand or climb.
fn all_well(b: &Battle) {
    for s in b.soldiers.iter().filter(|s| s.alive()) {
        let work = b.terrain.work_at(s.pos);
        assert!(!matches!(work, Work::Keep | Work::House), "a man of unit {} is in the keep at {}", s.unit, s.pos);
        assert!(b.def_of(s.unit).on_foot() || work != Work::Face, "a horse of unit {} climbs at {}", s.unit, s.pos);
    }
}

fn show(b: &Battle, u: usize) {
    let u = &b.units[u];
    let works: std::collections::BTreeMap<String, usize> = b.soldiers.iter().filter(|s| s.unit == u.id && s.alive()).fold(Default::default(), |mut m, s| { *m.entry(format!("{:?}{}", b.terrain.work_at(s.pos), b.terrain.level_at(s.pos))).or_default() += 1; m });
    println!("{:4}s {} c{:.0} a{:.0} {:?} march {} coh {:.1} path {:?} {works:?}", b.tick / 20, u.id, u.centroid, u.anchor, u.order, u.marching, u.cohesion_err, u.path);
}
fn main() {
    let mut b = siege(castle(8.0), &["katana_samurai"], &["yari_ashigaru"], Weather::Clear);
    out_of_the_way(&mut b, 1);
    b.teleport_unit(0, Vec2::new(350.0, 490.0), Vec2::Y);
    b.run_ticks(1);
    b.issue(0, Command::Move { unit: 0, dest: Vec2::new(350.0, 545.0), facing: Some(Vec2::Y), files: Some(20), run: false }).unwrap();
    for _ in 0..18 { b.run_ticks(20 * 8); show(&b, 0); }
    let mut b = siege(castle(8.0), &["katana_samurai"], &["yari_samurai"], Weather::Clear);
    b.teleport_unit(1, Vec2::new(420.0, 612.0), Vec2::Y);
    b.teleport_unit(0, Vec2::new(400.0, 534.0), Vec2::NEG_Y);
    for _ in 0..5 { b.run_ticks(20 * 4); show(&b, 0); show(&b, 1); }
}
