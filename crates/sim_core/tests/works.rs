//! Bridges, palisades and houses: who gets past them, and what they stop.
use sim_core::mapgen::{Bridge, Facing, House, River};
use sim_core::*;

fn field() -> MapDef {
    let mut m = MapDef::test_field();
    m.noise_amp = 0.0;
    m.hills.clear();
    m.forests.clear();
    m
}

fn battle(map: MapDef, ours: &[&str], theirs: &[&str]) -> Battle {
    let army = |units: &[&str]| ArmySetup {
        name: "army".into(),
        color: [1.0, 0.0, 0.0],
        units: units.iter().map(|u| u.to_string()).collect(),
        no_general: true,
    };
    let mut b = Battle::new(
        BattleSetup {
            map,
            armies: [army(ours), army(theirs)],
            seed: 5,
            weather: Weather::Clear,
            time_of_day: TimeOfDay::Day,
            time_limit_s: 0.0,
            attacker: None,
        },
        DefLibrary::builtin(),
    );
    let theirs: Vec<UnitId> = b.units.iter().filter(|u| u.side == 1).map(|u| u.id).collect();
    for id in theirs {
        b.teleport_unit(id, Vec2::new(700.0, 760.0), Vec2::NEG_Y);
    }
    b.issue(0, Command::StartBattle).unwrap();
    b
}

fn walk(b: &mut Battle, from: Vec2, dest: Vec2) {
    b.teleport_unit(0, from, Vec2::Y);
    b.issue(0, Command::Move { unit: 0, dest, facing: Some(Vec2::Y), files: Some(30), run: false }).unwrap();
}

/// Seconds until all of the first unit's men are past `y`. No man may stand
/// where he can't on the way.
fn seconds_until_past(b: &mut Battle, y: f32, limit: u64) -> f32 {
    let start = b.tick;
    loop {
        b.run_ticks(10);
        let mut behind = 0;
        for s in b.soldiers.iter().filter(|s| s.alive()) {
            let cavalry = b.def_of(s.unit).class.is_cavalry();
            assert!(b.terrain.can_enter(s.pos, cavalry), "a man of unit {} stands at {:?}", s.unit, s.pos);
            behind += (s.unit == 0 && s.pos.y < y) as u32;
        }
        let seconds = (b.tick - start) as f32 / TICK_HZ as f32;
        if behind == 0 {
            return seconds;
        }
        assert!(seconds < limit as f32, "{behind} men are still behind");
    }
}

fn bridged() -> MapDef {
    let mut m = field();
    m.rivers.push(River { points: vec![(0.0, 400.0), (800.0, 400.0)], width: 22.0, deep: true, fords: vec![] });
    m.bridges.push(Bridge { from: (400.0, 380.0), to: (400.0, 420.0), width: 12.0 });
    m
}

#[test]
fn a_bridge_is_a_level_road_over_the_river() {
    let t = bridged().build();
    let mut last = t.height_at(Vec2::new(400.0, 370.0));
    for y in 371..430 {
        let p = Vec2::new(400.0, y as f32);
        let h = t.height_at(p);
        assert!(t.passable(p) && (h - last).abs() < 0.45, "a step of {} m at {p:?}", h - last);
        last = h;
    }
    let (cx, cy) = t.cell_of(Vec2::new(400.0, 400.0)).unwrap();
    assert_eq!((t.kind_cell(cx, cy), t.ground_kind(cx, cy)), (TerrainKind::Road, TerrainKind::DeepWater));
    assert!(!t.passable(Vec2::new(420.0, 400.0)));
}

#[test]
fn units_file_over_a_bridge() {
    for unit in ["yari_ashigaru", "yari_cavalry"] {
        let mut b = battle(bridged(), &[unit], &["yari_ashigaru"]);
        walk(&mut b, Vec2::new(330.0, 330.0), Vec2::new(420.0, 480.0));
        seconds_until_past(&mut b, 420.0, 420);
    }
}

#[test]
fn men_climb_a_palisade_and_horses_go_round() {
    let mut fenced = field();
    fenced.palisades.push(vec![(200.0, 402.0), (500.0, 402.0)]);
    let time = |map: MapDef, unit| {
        let mut b = battle(map, &[unit], &["yari_ashigaru"]);
        walk(&mut b, Vec2::new(350.0, 370.0), Vec2::new(350.0, 450.0));
        seconds_until_past(&mut b, 410.0, 300)
    };
    let (open, climbing) = (time(field(), "yari_ashigaru"), time(fenced.clone(), "yari_ashigaru"));
    assert!(climbing > open + 5.0 && climbing < open + 60.0, "{open} s without, {climbing} s with");
    let (open, round) = (time(field(), "yari_cavalry"), time(fenced, "yari_cavalry"));
    assert!(round > open + 20.0, "{open} s without, {round} s with");
}

#[test]
fn horsemen_get_at_men_behind_a_palisade() {
    let mut map = field();
    map.palisades.push(vec![(280.0, 402.0), (420.0, 402.0)]);
    for k in 0..20 {
        let mut b = battle(map.clone(), &["yari_cavalry"], &["yumi_ashigaru"]);
        b.reseed(k);
        b.teleport_unit(0, Vec2::new(330.0 + 2.0 * k as f32, 340.0), Vec2::Y);
        b.teleport_unit(1, Vec2::new(350.0, 425.0), Vec2::NEG_Y);
        b.issue(0, Command::Attack { unit: 0, target: 1, run: true }).unwrap();
        // The archers may run away before it comes to blows.
        let of = |b: &Battle, unit| b.soldiers.iter().filter(|s| s.unit == unit && s.alive()).map(|s| s.pos).collect::<Vec<_>>();
        let reached = |b: &Battle| {
            let archers = of(b, 1);
            of(b, 0).iter().any(|r| r.y > 404.0 && archers.iter().any(|a| a.distance(*r) < 4.0))
        };
        while !reached(&b) {
            assert!(b.tick < 20 * 120, "start {k}: the riders are at {:?}", b.units[0].centroid);
            b.run_ticks(5);
            assert!(b.phase == Phase::Battle || reached(&b), "start {k}: over before they arrived");
        }
    }
}

#[test]
fn nobody_gets_stuck_at_a_village() {
    let mut map = field();
    for (x, y, facing) in [(330.0, 400.0, Facing::South), (352.0, 404.0, Facing::East), (374.0, 398.0, Facing::North)] {
        map.houses.push(House { x, y, facing });
    }
    for unit in ["yari_ashigaru", "yari_cavalry"] {
        let mut b = battle(map.clone(), &[unit], &["yari_ashigaru"]);
        walk(&mut b, Vec2::new(350.0, 360.0), Vec2::new(350.0, 460.0));
        seconds_until_past(&mut b, 420.0, 200);
    }
}

#[test]
fn houses_hide_and_palisades_cover() {
    let mut map = field();
    map.houses.push(House { x: 400.0, y: 400.0, facing: Facing::South });
    let t = map.build();
    let eye = |x: f32, y: f32| Vec2::new(x, y).extend(t.height_at(Vec2::new(x, y)) + 1.7);
    assert_eq!(t.work_at(Vec2::new(400.0, 400.0)), Work::House);
    assert!(!t.line_of_sight(eye(400.0, 360.0), eye(400.0, 440.0)));
    assert!(t.line_of_sight(eye(420.0, 360.0), eye(420.0, 440.0)));

    let losses = |fence: Option<f32>| -> usize {
        (0..12)
            .map(|seed| {
                let mut map = field();
                map.palisades.extend(fence.map(|y| vec![(300.0, y), (500.0, y)]));
                let mut b = battle(map, &["teppo_ashigaru"], &["yari_ashigaru"]);
                b.reseed(seed);
                b.teleport_unit(0, Vec2::new(400.0, 390.0), Vec2::Y);
                b.teleport_unit(1, Vec2::new(400.0, 460.0), Vec2::NEG_Y);
                b.run_ticks(20 * 12); // before anyone runs away
                b.soldiers.iter().filter(|s| s.unit == 1 && !s.alive()).count()
            })
            .sum()
    };
    let (open, theirs, ours) = (losses(None), losses(Some(446.0)), losses(Some(398.0)));
    assert!(theirs * 10 < open * 8, "{open} fall in the open, {theirs} behind a palisade");
    assert!(ours * 10 > open * 7, "{open} fall in the open, {ours} if the shooters have the palisade");
}
