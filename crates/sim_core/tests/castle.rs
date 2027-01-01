//! Castles: their ground, getting into them and holding them.
use sim_core::mapgen::{Building, BuildingDef, CastleDef, Facing, GateDef, KeepDef, Tier};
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
        buildings: vec![],
    });
    m
}

/// The same with buildings in it: what, its middle, and where its door looks.
fn town(buildings: &[(Building, f32, f32, Facing)]) -> MapDef {
    let mut m = castle(4.0);
    m.castle.as_mut().unwrap().buildings = buildings.iter().map(|&(kind, x, y, facing)| BuildingDef { kind, x, y, facing }).collect();
    m
}

fn built(b: &Battle, kind: Building) -> u16 {
    state(b).pieces.iter().position(|p| p.building() == Some(kind)).unwrap() as u16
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

/// Moves a unit at once, and lets it notice.
fn put(b: &mut Battle, unit: UnitId, at: Vec2, facing: Vec2) {
    b.teleport_unit(unit, at, facing);
    b.run_ticks(1);
}

/// Every man stands where one can stand or climb.
fn all_well(b: &Battle) {
    for s in b.soldiers.iter().filter(|s| s.alive()) {
        let work = b.terrain.work_at(s.pos);
        assert!(!matches!(work, Work::Keep | Work::House), "a man of unit {} is in the keep at {}", s.unit, s.pos);
        assert!(b.def_of(s.unit).on_foot() || work != Work::Face, "a horse of unit {} climbs at {}", s.unit, s.pos);
    }
}

#[test]
fn a_castle_is_raised_ground_with_steep_faces() {
    let t = castle(8.0).build();
    let h = |x: f32, y: f32| t.height_at(Vec2::new(x, y));
    let ground = h(400.0, 470.0);
    assert!((h(340.0, 560.0) - ground - 8.0).abs() < 0.01 && (h(380.0, 600.0) - ground - 16.0).abs() < 0.01);
    // A face rises within one cell, the ramp by a half.
    assert!(h(340.0, 519.0) - ground < 0.01 && h(340.0, 525.0) - ground > 7.9);
    assert!((h(400.0, 512.0) - ground - 4.0).abs() < 0.01);
    assert_eq!(t.work_at(Vec2::new(340.0, 522.0)), Work::Face);
    assert_eq!(t.work_at(Vec2::new(340.0, 526.0)), Work::Rampart);
    assert_eq!(t.work_at(Vec2::new(400.0, 522.0)), Work::Gate);
    assert_eq!(t.work_at(Vec2::new(400.0, 512.0)), Work::Ramp);
    assert_eq!([t.level_at(Vec2::new(400.0, 480.0)), t.level_at(Vec2::new(340.0, 560.0)), t.level_at(Vec2::new(380.0, 600.0))], [0, 1, 2]);
}

#[test]
fn every_castle_that_comes_with_the_game_can_be_built() {
    let maps = content::load_maps(&content::find_assets_dir());
    let castles: Vec<_> = maps.iter().filter(|(_, m)| m.castle.is_some()).collect();
    assert!(castles.len() >= 3);
    for (id, m) in castles {
        assert_eq!(m.castle.as_ref().unwrap().problem(m.width, m.depth, m.cell), None, "{id}");
        assert_eq!(m.castle_side(), Some(1), "{id}");
        assert!(m.build().castle.is_some());
        let back = m.mirrored();
        assert_eq!((back.castle_side(), back.castle.as_ref().unwrap().problem(m.width, m.depth, m.cell)), (Some(0), None), "{id}");
        assert_eq!(format!("{:?}", back.mirrored()), format!("{m:?}"));
    }
}

#[test]
fn the_garrison_starts_on_the_walls_and_stays_there() {
    let mut b =
        siege(castle(8.0), &["yari_ashigaru"], &["yumi_ashigaru", "teppo_ashigaru", "yari_samurai", "yari_cavalry"], Weather::Clear);
    let level: Vec<u8> = (1..5).map(|u| b.terrain.level_at(b.units[u].centroid)).collect();
    assert!(level[..2].iter().all(|&l| l > 0) && level[3] == 2, "{level:?}");
    let before: Vec<Vec2> = b.soldiers.iter().map(|s| s.pos).collect();
    b.run_ticks(20 * 60);
    all_well(&b);
    for (s, p) in b.soldiers.iter().zip(before).filter(|(s, _)| s.side == 1) {
        assert!(b.terrain.level_at(s.pos) > 0 && s.pos.distance(p) < 12.0, "a man of unit {} went from {p} to {}", s.unit, s.pos);
    }
}

#[test]
fn men_climb_walls_and_horses_and_guns_do_not() {
    let climbers = ["katana_samurai", "yari_ashigaru", "naginata_monk", "yumi_monk", "teppo_samurai"].map(|u| (u, true));
    for (unit, climbs) in climbers.into_iter().chain(["yari_cavalry", "katana_cavalry", "ozutsu"].map(|u| (u, false))) {
        let mut b = siege(castle(8.0), &[unit], &["yari_ashigaru"], Weather::Clear);
        out_of_the_way(&mut b, 1);
        put(&mut b, 0, Vec2::new(350.0, 490.0), Vec2::Y);
        b.issue(0, Command::Move { unit: 0, dest: Vec2::new(350.0, 545.0), facing: Some(Vec2::Y), files: Some(20), run: false }).unwrap();
        for _ in 0..12 {
            b.run_ticks(20 * 15);
            all_well(&b);
        }
        let (up, all) = (at_level(&b, 0, 1), b.units[0].initial as usize);
        if climbs {
            assert!(up * 10 >= all * 7, "{up} of {all} {unit} got up");
        } else {
            assert_eq!(up, 0, "{unit}");
        }
    }
}

/// Dead, and all who fell, when 80 samurai climb by hand or on ladders.
fn climb(wall: f32, weather: Weather, ladders: bool) -> (usize, usize) {
    let mut sum = (0, 0);
    for seed in 0..4 {
        let mut b = siege(castle(wall), &["katana_samurai"], &["yari_ashigaru"], weather);
        b.reseed(seed);
        out_of_the_way(&mut b, 1);
        if !ladders {
            b.units[0].ladders = 0;
        }
        put(&mut b, 0, Vec2::new(350.0, 490.0), Vec2::Y);
        b.issue(0, Command::Move { unit: 0, dest: Vec2::new(350.0, 545.0), facing: Some(Vec2::Y), files: Some(20), run: false }).unwrap();
        b.run_ticks(20 * 240);
        sum.0 += b.soldiers.iter().filter(|s| s.unit == 0 && !s.alive()).count();
        sum.1 += b.soldiers.iter().filter(|s| s.unit == 0 && s.fall.is_some()).count();
    }
    sum
}

#[test]
fn the_higher_the_wall_the_more_men_fall_to_their_death() {
    let [low, middle, high] = [4.0, 8.0, 12.0].map(|h| climb(h, Weather::Clear, false));
    println!("of 320, dead and fallen: {low:?} from 4 m, {middle:?} from 8 m, {high:?} from 12 m");
    assert!(low.0 * 3 < middle.0 && middle.0 < high.0, "{low:?} {middle:?} {high:?}");
    assert!((15..110).contains(&high.0));
    let wet = climb(8.0, Weather::Rain, false);
    let ladders = climb(8.0, Weather::Clear, true);
    println!("from 8 m in the rain {wet:?}, with ladders {ladders:?}");
    assert!(wet.1 > middle.1 && ladders.1 < middle.1, "rain {wet:?}, dry {middle:?}, ladders {ladders:?}");
}

#[test]
fn a_gate_keeps_the_enemy_out_until_it_is_rammed() {
    let mut b = siege(castle(8.0), &["yari_ashigaru", "yari_cavalry"], &["yari_ashigaru"], Weather::Clear);
    out_of_the_way(&mut b, 2);
    let gate = find(&b, PieceKind::Gate, 0);
    put(&mut b, 0, Vec2::new(400.0, 480.0), Vec2::Y);
    put(&mut b, 1, Vec2::new(400.0, 440.0), Vec2::Y);
    // Horsemen alone find no way in.
    b.issue(0, Command::Move { unit: 1, dest: Vec2::new(340.0, 560.0), facing: None, files: None, run: false }).unwrap();
    b.run_ticks(20 * 60);
    assert_eq!(at_level(&b, 1, 1), 0);
    assert_eq!(b.issue(0, Command::Assault { unit: 1, piece: gate, run: false }), Err(CommandError::BadTarget));
    b.issue(0, Command::Halt { unit: 1 }).unwrap();
    b.issue(0, Command::Assault { unit: 0, piece: gate, run: false }).unwrap();
    let start = b.tick;
    while state(&b).pieces[gate as usize].stands() {
        assert!(b.tick - start < 20 * 300, "the gate still has {} hp", state(&b).pieces[gate as usize].hp);
        b.run_ticks(20);
    }
    let seconds = (b.tick - start) / 20;
    assert!((50..250).contains(&seconds), "{seconds} s");
    b.issue(0, Command::Move { unit: 1, dest: Vec2::new(340.0, 560.0), facing: None, files: None, run: false }).unwrap();
    b.run_ticks(20 * 90);
    all_well(&b);
    assert!(at_level(&b, 1, 1) > 35, "{} riders are inside", at_level(&b, 1, 1));
}

#[test]
fn the_holder_goes_through_his_gates_and_an_enemy_left_alone_takes_them() {
    let mut b = siege(castle(8.0), &["katana_samurai"], &["yari_samurai"], Weather::Clear);
    put(&mut b, 1, Vec2::new(400.0, 480.0), Vec2::Y);
    put(&mut b, 0, Vec2::new(60.0, 40.0), Vec2::Y);
    b.issue(1, Command::Move { unit: 1, dest: Vec2::new(420.0, 612.0), facing: None, files: None, run: false }).unwrap();
    b.run_ticks(20 * 200);
    assert!(at_level(&b, 1, 2) > 70, "{} got home", at_level(&b, 1, 2));
    let gate = find(&b, PieceKind::Gate, 0);
    put(&mut b, 0, Vec2::new(400.0, 534.0), Vec2::NEG_Y);
    b.run_ticks(20 * 20);
    assert_eq!(state(&b).pieces[gate as usize].holder, 0);
}

#[test]
fn guns_break_a_wall_and_everybody_walks_in() {
    let mut b = siege(castle(8.0), &["ozutsu", "ozutsu", "yari_cavalry"], &["yari_ashigaru"], Weather::Clear);
    out_of_the_way(&mut b, 3);
    let wall = b.terrain.piece_at(Vec2::new(350.0, 522.0)).unwrap();
    for unit in 0..2 {
        put(&mut b, unit, Vec2::new(310.0 + 60.0 * unit as f32, 300.0), Vec2::Y);
        b.issue(0, Command::Assault { unit, piece: wall, run: false }).unwrap();
    }
    put(&mut b, 2, Vec2::new(350.0, 420.0), Vec2::Y);
    while state(&b).pieces[wall as usize].stands() {
        assert!(b.tick < 20 * 400, "{} hp are left", state(&b).pieces[wall as usize].hp);
        b.run_ticks(20);
    }
    println!("breached after {} s", b.tick / 20);
    // Two batteries take more than a volley or two.
    assert!(b.tick > 20 * 25);
    assert_eq!(b.terrain.work_at(Vec2::new(350.0, 522.0)), Work::Rubble);
    b.issue(0, Command::Move { unit: 2, dest: Vec2::new(350.0, 560.0), facing: None, files: None, run: false }).unwrap();
    b.run_ticks(20 * 120);
    all_well(&b);
    assert!(at_level(&b, 2, 1) > 30, "{} riders are inside", at_level(&b, 2, 1));
}

#[test]
fn fire_takes_a_tower_unless_it_rains_or_somebody_puts_it_out() {
    let burns = |weather, garrison: bool, archers: usize| {
        let mut b = siege(castle(4.0), &vec!["yumi_ashigaru"; archers], &["yari_ashigaru"], weather);
        let tower =
            state(&b).pieces.iter().position(|p| p.kind == PieceKind::Tower && p.centre().y < 560.0 && p.centre().x < 400.0).unwrap()
                as u16;
        if garrison {
            put(&mut b, 1, Vec2::new(350.0, 545.0), Vec2::NEG_Y);
        } else {
            out_of_the_way(&mut b, 1);
        }
        for unit in 0..archers as u32 {
            let id = if unit == 0 { 0 } else { unit };
            put(&mut b, id, Vec2::new(300.0 + 50.0 * unit as f32, 430.0), Vec2::Y);
            b.issue(0, Command::Assault { unit: id, piece: tower, run: false }).unwrap();
        }
        b.run_ticks(20 * 420);
        println!("{weather:?}, garrison {garrison}, {archers} companies: {:?}", state(&b).pieces[tower as usize]);
        !state(&b).pieces[tower as usize].stands()
    };
    assert!(burns(Weather::Clear, false, 1));
    assert!(!burns(Weather::Rain, true, 1));
}

#[test]
fn buildings_stand_in_the_way_of_men_and_sight() {
    let map = town(&[(Building::Hall, 342.0, 600.0, Facing::West)]);
    assert_eq!(map.castle.as_ref().unwrap().problem(map.width, map.depth, map.cell), None);
    let mut b = siege(map, &["katana_samurai"], &["yari_ashigaru"], Weather::Clear);
    out_of_the_way(&mut b, 1);
    let hall = state(&b).pieces[built(&b, Building::Hall) as usize].clone();
    let (south, north) = (Vec2::new(342.0, 575.0), Vec2::new(342.0, 630.0));
    let eye = |p: Vec2| p.extend(b.terrain.height_at(p) + 1.7);
    assert!(!b.terrain.line_of_sight(eye(south), eye(north)));
    assert!(b.terrain.line_of_sight(eye(south + Vec2::X * 12.0), eye(north + Vec2::X * 12.0)));
    put(&mut b, 0, south, Vec2::Y);
    b.issue(0, Command::Move { unit: 0, dest: north, facing: Some(Vec2::Y), files: Some(8), run: false }).unwrap();
    for _ in 0..40 {
        b.run_ticks(20);
        all_well(&b);
        assert!(men(&b, 0).all(|s| hall.cells.distance(s.pos) > 0.0));
    }
    let there = men(&b, 0).filter(|s| s.pos.y > 618.0).count();
    assert!(there > 70, "{there} got round it");
}

#[test]
fn a_building_needs_room() {
    let wrong = |at: &[(Building, f32, f32, Facing)]| {
        let m = town(at);
        m.castle.as_ref().unwrap().problem(m.width, m.depth, m.cell)
    };
    assert_eq!(wrong(&[(Building::Stable, 344.0, 600.0, Facing::West), (Building::Powder, 344.0, 620.0, Facing::West)]), None);
    // On the wall, across the foot of the inner one, outside, and on top of another.
    assert!(wrong(&[(Building::Stable, 326.0, 600.0, Facing::West)]).is_some());
    assert!(wrong(&[(Building::Stable, 360.0, 600.0, Facing::West)]).is_some());
    assert!(wrong(&[(Building::Stable, 200.0, 200.0, Facing::West)]).is_some());
    assert!(wrong(&[(Building::Hall, 342.0, 600.0, Facing::West), (Building::Powder, 344.0, 604.0, Facing::West)]).is_some());
}

#[test]
fn guns_bring_a_building_down_and_its_ruin_can_be_crossed() {
    let mut b = siege(town(&[(Building::Barracks, 348.0, 540.0, Facing::South)]), &["ozutsu"], &["yari_ashigaru"], Weather::Clear);
    out_of_the_way(&mut b, 1);
    let house = built(&b, Building::Barracks);
    let at = state(&b).pieces[house as usize].centre();
    put(&mut b, 0, Vec2::new(348.0, 330.0), Vec2::Y);
    b.issue(0, Command::Assault { unit: 0, piece: house, run: false }).unwrap();
    while b.terrain.work_at(at) == Work::House {
        assert!(b.tick < 20 * 600, "{:?}", state(&b).pieces[house as usize]);
        b.run_ticks(20);
    }
    println!("shot down after {} s", b.tick / 20);
    assert!(b.terrain.work_at(at) == Work::Ruin && b.terrain.passable(at));
    assert!(b.terrain.speed_factor(at, false) < 0.6);
}

#[test]
fn holding_the_top_wins_the_siege() {
    let mut b = siege(castle(4.0), &["katana_samurai"], &["yari_ashigaru"], Weather::Clear);
    out_of_the_way(&mut b, 1);
    put(&mut b, 0, Vec2::new(400.0, 600.0), Vec2::Y);
    b.run_ticks(20 * 150);
    assert_eq!(b.phase, Phase::Battle);
    b.run_ticks(20 * 40);
    let r = b.result.as_ref().expect("the castle is taken");
    assert_eq!(r.winner, Some(0), "{}", r.reason);
    assert!(r.reason.contains("taken the castle"), "{}", r.reason);
}

#[test]
fn a_siege_replays_exactly() {
    let run = || {
        let mut b = siege(castle(8.0), &["katana_samurai", "yumi_samurai", "mangonel"], &["yari_samurai", "teppo_ashigaru"], Weather::Rain);
        let (gate, tower) = (find(&b, PieceKind::Gate, 0), find(&b, PieceKind::Tower, 0));
        b.issue(0, Command::Move { unit: 0, dest: Vec2::new(350.0, 545.0), facing: None, files: None, run: true }).unwrap();
        b.issue(0, Command::Assault { unit: 1, piece: tower, run: false }).unwrap();
        b.issue(0, Command::Assault { unit: 2, piece: gate, run: false }).unwrap();
        b.run_ticks(20 * 240);
        b
    };
    let b = run();
    assert_eq!(b.state_hash(), run().state_hash());
    let text = replay::Replay::from_battle(&b, BUILTIN_UNITS).to_ron();
    let r = replay::Replay::from_ron(&text).unwrap();
    let (mut again, mut player) = replay::ReplayPlayer::start(&r).unwrap();
    assert!(player.run_to_end(&mut again));
}

/// The models are made to these measures.
#[test]
fn the_models_have_the_same_measures() {
    #[derive(serde::Deserialize)]
    #[allow(dead_code)]
    struct Measures {
        cell: f32,
        heights: [f32; 3],
        gate_cells: usize,
        ramp_run: f32,
        parapet: f32,
        barricade: f32,
        gatehouse: f32,
        tower: f32,
        keeps: [f32; 2],
        keep_cells: usize,
        tower_cells: usize,
    }
    let text = std::fs::read_to_string(content::find_assets_dir().join("siege/pieces.ron")).unwrap();
    let m: Measures = ron::from_str(&text).unwrap();
    assert_eq!((m.cell, m.heights, m.parapet), (mapgen::CASTLE_CELL, mapgen::WALL_HEIGHTS, mapgen::PARAPET_HEIGHT));
    assert_eq!((m.gatehouse, m.keeps), (mapgen::GATE_HEIGHT, mapgen::KEEP_HEIGHTS));
    assert_eq!((m.gate_cells, m.keep_cells, m.tower_cells, m.ramp_run), (2, 5, 2, 2.0));
}
