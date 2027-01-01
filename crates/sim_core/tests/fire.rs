//! What burning castles do to those near them.
use sim_core::mapgen::{Building, BuildingDef, CastleDef, Facing, GateDef, KeepDef, Tier};
use sim_core::*;

/// A field with one wide storey and these buildings in it.
fn town(buildings: &[(Building, f32, f32)], wind: (f32, f32)) -> MapDef {
    let mut m = MapDef::test_field();
    (m.noise_amp, m.hills, m.forests, m.wind) = (0.0, vec![], vec![], Some(wind));
    m.castle = Some(CastleDef {
        name: "Test".into(),
        tiers: vec![Tier {
            x: 300.0,
            y: 440.0,
            w: 240.0,
            h: 240.0,
            wall: 4.0,
            gates: vec![GateDef { side: Facing::South, at: 420.0 }],
            towers: vec![],
        }],
        keep: KeepDef { x: 420.0, y: 650.0, storeys: 3 },
        barricades: vec![],
        buildings: buildings.iter().map(|&(kind, x, y)| BuildingDef { kind, x, y, facing: Facing::South }).collect(),
    });
    assert_eq!(m.castle.as_ref().unwrap().problem(m.width, m.depth, m.cell), None);
    m
}

fn battle(map: MapDef, ours: &[&str], theirs: &[&str], weather: Weather, time: TimeOfDay, seed: u64) -> Battle {
    let army = |units: &[&str]| ArmySetup {
        name: "army".into(),
        color: [1.0, 0.0, 0.0],
        units: units.iter().map(|u| u.to_string()).collect(),
        no_general: true,
    };
    let setup =
        BattleSetup { map, armies: [army(ours), army(theirs)], seed, weather, time_of_day: time, time_limit_s: 0.0, attacker: Some(0) };
    let mut b = Battle::new(setup, DefLibrary::builtin());
    b.issue(0, Command::StartBattle).unwrap();
    b
}

fn calm(buildings: &[(Building, f32, f32)], ours: &[&str]) -> Battle {
    let mut b = battle(town(buildings, (0.0, 0.0)), ours, &["yari_ashigaru"], Weather::Clear, TimeOfDay::Day, 5);
    b.teleport_unit(ours.len() as UnitId, Vec2::new(60.0, 760.0), Vec2::NEG_Y);
    b
}

fn pieces(b: &mut Battle) -> &mut Vec<Piece> {
    &mut b.terrain.castle.as_mut().unwrap().pieces
}

/// The pieces that are buildings, in the order in which they were given.
fn houses(b: &Battle) -> Vec<usize> {
    let c = b.terrain.castle.as_ref().unwrap();
    (0..c.pieces.len()).filter(|&i| c.pieces[i].building().is_some()).collect()
}

fn men(b: &Battle, unit: UnitId) -> Vec<&Soldier> {
    b.soldiers.iter().filter(|s| s.unit == unit && s.alive()).collect()
}

#[test]
fn men_step_back_from_a_fire() {
    let mut b = calm(&[(Building::Barracks, 420.0, 540.0)], &["yari_ashigaru"]);
    let house = houses(&b)[0];
    b.teleport_unit(0, Vec2::new(420.0, 534.5), Vec2::Y);
    b.run_ticks(20);
    let nearest = |b: &Battle| {
        let cells = b.terrain.castle.as_ref().unwrap().pieces[house].cells;
        men(b, 0).iter().map(|s| cells.distance(s.pos)).fold(99.0, f32::min)
    };
    let before = (nearest(&b), b.units[0].alive);
    pieces(&mut b)[house].fire = 0.9;
    b.run_ticks(20 * 20);
    let after = (nearest(&b), b.units[0].alive);
    println!("{before:?} {after:?}");
    assert!(before.0 < 2.5 && after.0 > 3.0, "{before:?} {after:?}");
    assert!(before.1 - after.1 <= 4, "{before:?} {after:?}");
    assert!(men(&b, 0).iter().all(|s| b.terrain.heat_at(s.pos) < 0.2));
}

#[test]
fn who_stays_in_a_fire_burns() {
    let mut b = calm(&[(Building::Barracks, 420.0, 540.0)], &["yari_ashigaru"]);
    let house = houses(&b)[0];
    pieces(&mut b)[house].fire = 1.0;
    let all = b.units[0].alive;
    for _ in 0..8 {
        // However often they are driven back.
        b.teleport_unit(0, Vec2::new(420.0, 535.5), Vec2::Y);
        b.run_ticks(40);
    }
    println!("{} of {all} left", b.units[0].alive);
    // Only the first rank stood where it is that hot.
    assert!(b.units[0].alive < all - 8 && b.units[0].alive > all / 2);
}

#[test]
fn horses_go_no_nearer_than_they_must() {
    let closest = |unit: &str| {
        let mut b = calm(&[(Building::Stable, 380.0, 540.0)], &[unit]);
        let house = houses(&b)[0];
        (pieces(&mut b)[house].fire, pieces(&mut b)[house].burnt) = (1.0, 0.0);
        b.teleport_unit(0, Vec2::new(380.0, 490.0), Vec2::Y);
        b.run_ticks(20);
        let dest = Vec2::new(380.0, 590.0);
        b.issue(0, Command::Move { unit: 0, dest, facing: None, files: Some(6), run: true }).unwrap();
        let mut hottest = 0.0f32;
        for _ in 0..40 {
            pieces(&mut b)[house].burnt = 0.0;
            b.run_ticks(20);
            hottest = men(&b, 0).iter().map(|s| b.terrain.heat_at(s.pos)).fold(hottest, f32::max);
        }
        assert!(b.units[0].centroid.distance(dest) < 15.0, "{unit} got to {}", b.units[0].centroid);
        hottest
    };
    let (men, horses) = (closest("yari_ashigaru"), closest("yari_cavalry"));
    println!("the hottest place: men {men}, horses {horses}");
    assert!(horses < 0.3 && men < 0.6);
}

#[test]
fn sparks_go_with_the_wind() {
    let (mut down, mut up) = (0, 0);
    for seed in 0..30 {
        let map = town(&[(Building::Stable, 420.0, 540.0), (Building::Stable, 444.0, 540.0), (Building::Stable, 396.0, 540.0)], (0.9, 0.0));
        let mut b = battle(map, &["yari_ashigaru"], &["yari_ashigaru"], Weather::Clear, TimeOfDay::Day, seed);
        b.teleport_unit(1, Vec2::new(60.0, 760.0), Vec2::NEG_Y);
        let h = houses(&b);
        pieces(&mut b)[h[0]].fire = 1.0;
        b.run_ticks(20 * 60);
        down += i32::from(pieces(&mut b)[h[1]].fire > 0.0);
        up += i32::from(pieces(&mut b)[h[2]].fire > 0.0);
    }
    println!("{down} downwind, {up} upwind");
    assert!(down >= 15 && up <= down / 3, "{down} {up}");
}

#[test]
fn what_a_building_is_made_of_counts() {
    let burns_for = |kind: Building| {
        let mut b = calm(&[(kind, 420.0, 540.0)], &["yari_ashigaru"]);
        let h = houses(&b)[0];
        pieces(&mut b)[h].fire = 0.2;
        let mut s = 0;
        while pieces(&mut b)[h].stands() && s < 900 {
            b.run_ticks(20);
            s += 1;
        }
        s
    };
    let [stable, barracks, store] = [Building::Stable, Building::Barracks, Building::Storehouse].map(burns_for);
    println!("{stable} {barracks} {store} s");
    assert!(stable < barracks && barracks < store);
}

#[test]
fn nobody_sees_through_smoke() {
    let mut b = battle(
        town(&[(Building::Hall, 420.0, 540.0)], (0.9, 0.0)),
        &["yari_ashigaru"],
        &["yari_ashigaru"],
        Weather::Clear,
        TimeOfDay::Day,
        5,
    );
    let h = houses(&b)[0];
    let eye = |b: &Battle, x: f32, y: f32| Vec2::new(x, y).extend(b.terrain.height_at(Vec2::new(x, y)) + 1.7);
    // Across the smoke behind the hall, and across the clear air before it.
    let sees = |b: &Battle, x: f32| b.terrain.line_of_sight(eye(b, x, 500.0), eye(b, x, 590.0));
    assert!(sees(&b, 455.0) && sees(&b, 385.0));
    pieces(&mut b)[h].fire = 1.0;
    b.run_ticks(20);
    assert!(!sees(&b, 455.0) && sees(&b, 385.0));
}

#[test]
fn a_fire_gives_away_by_night_who_stands_near_it() {
    let sees = |fire: f32| {
        let map = town(&[(Building::Hall, 420.0, 540.0)], (0.0, 0.0));
        let mut b = battle(map, &["yari_ashigaru"], &["yari_ashigaru"], Weather::Clear, TimeOfDay::Night, 5);
        // Both inside, so that no wall is between them.
        b.teleport_unit(0, Vec2::new(314.0, 456.0), Vec2::X);
        b.teleport_unit(1, Vec2::new(486.0, 560.0), Vec2::NEG_X);
        let h = houses(&b)[0];
        pieces(&mut b)[h].fire = fire;
        b.run_ticks(30);
        b.visible[0][1]
    };
    assert!(!sees(0.0) && sees(1.0));
}

#[test]
fn powder_blows_up_when_it_burns_but_not_when_it_is_shot() {
    let mut b = calm(&[(Building::Powder, 420.0, 540.0), (Building::Stable, 436.0, 540.0)], &["yari_ashigaru"]);
    let h = houses(&b);
    b.teleport_unit(0, Vec2::new(420.0, 534.5), Vec2::Y);
    let all = b.units[0].alive;
    pieces(&mut b)[h[0]].fire = 0.5;
    let mut loud = false;
    for _ in 0..11 {
        b.run_ticks(1);
        loud |= b.events.iter().any(|e| matches!(e, BattleEvent::Explosion { .. }));
    }
    println!("{} of {all} left", b.units[0].alive);
    assert!(loud && !pieces(&mut b)[h[0]].stands());
    assert!(b.units[0].alive < all * 3 / 4 && b.units[0].alive > all / 10);
    let stable = pieces(&mut b)[h[1]].clone();
    assert!(!stable.stands() || stable.fire > 0.0);

    let mut b = calm(&[(Building::Powder, 420.0, 540.0)], &["ozutsu"]);
    let store = houses(&b)[0] as u16;
    b.teleport_unit(0, Vec2::new(420.0, 340.0), Vec2::Y);
    b.issue(0, Command::Assault { unit: 0, piece: store, run: false }).unwrap();
    let mut s = 0;
    while pieces(&mut b)[store as usize].stands() {
        b.run_ticks(20);
        assert!(!b.events.iter().any(|e| matches!(e, BattleEvent::Explosion { .. })));
        s += 1;
        assert!(s < 900);
    }
}

/// Men stand round a building when it is shot to pieces. Returns how many of
/// those beside it and of those ten metres off are dead a few seconds later.
fn crushed(kind: Building, burnt: bool) -> (usize, usize, usize, usize) {
    let (mut near, mut near_dead, mut far, mut far_dead) = (0, 0, 0, 0);
    for seed in 0..12 {
        let map = town(&[(kind, 420.0, 540.0)], (0.0, 0.0));
        let mut b = battle(map, &["yari_ashigaru", "yari_ashigaru"], &["yari_ashigaru"], Weather::Clear, TimeOfDay::Day, seed);
        b.teleport_unit(2, Vec2::new(60.0, 760.0), Vec2::NEG_Y);
        let house = houses(&b)[0];
        let cells = pieces(&mut b)[house].cells;
        let south = cells.metres().0.y;
        b.teleport_unit(0, Vec2::new(420.0, south - 0.7), Vec2::Y);
        b.teleport_unit(1, Vec2::new(420.0, south - 22.0), Vec2::Y);
        b.run_ticks(1);
        let of = |b: &Battle, lo: f32, hi: f32| {
            let d = |s: &Soldier| cells.distance(s.pos);
            b.soldiers.iter().enumerate().filter(|(_, s)| s.alive() && d(s) >= lo && d(s) < hi).map(|(i, _)| i).collect::<Vec<_>>()
        };
        let (beside, apart) = (of(&b, 0.0, 2.0), of(&b, 20.0, 40.0));
        if burnt {
            (pieces(&mut b)[house].fire, pieces(&mut b)[house].burnt) = (0.3, 0.999);
        } else {
            b.break_piece(house as u16);
        }
        let mut fell = false;
        for _ in 0..20 * 8 {
            b.run_ticks(1);
            let now = b.events.iter().any(|e| matches!(e, BattleEvent::PieceFell { .. }));
            // Nobody walks over it before it has landed.
            assert!(fell || now || !b.terrain.passable(Vec2::new(420.0, 540.0)));
            fell |= now;
        }
        assert!(fell && b.terrain.passable(Vec2::new(420.0, 540.0)));
        // What burnt is too hot to step into at first.
        assert_eq!(pieces(&mut b)[house].glows(), burnt);
        let dead = |ids: &[usize]| ids.iter().filter(|&&i| !b.soldiers[i].alive()).count();
        (near, near_dead) = (near + beside.len(), near_dead + dead(&beside));
        (far, far_dead) = (far + apart.len(), far_dead + dead(&apart));
    }
    (near_dead, near, far_dead, far)
}

#[test]
fn a_building_that_is_shot_down_buries_those_beside_it() {
    for kind in [Building::Barracks, Building::Hall] {
        let (dead, all, far_dead, far) = crushed(kind, false);
        println!("{kind:?} shot: {dead} of {all} beside it, {far_dead} of {far} further off");
        let share = dead as f32 / all as f32;
        assert!((0.25..0.65).contains(&share) && far_dead == 0 && far > 0, "{share}");
    }
}

#[test]
fn a_building_that_burns_down_gives_more_warning() {
    let (dead, all, ..) = crushed(Building::Hall, true);
    let (shot, of, ..) = crushed(Building::Hall, false);
    println!("burnt: {dead} of {all}, shot: {shot} of {of}");
    assert!((dead as f32 / all as f32) < shot as f32 / of as f32);
}

#[test]
fn the_garrison_burns_its_own_and_lets_it_burn() {
    let map = town(&[(Building::Barracks, 420.0, 540.0)], (0.0, 0.0));
    let mut b = battle(map, &["ozutsu"], &["yari_ashigaru", "ozutsu"], Weather::Clear, TimeOfDay::Day, 5);
    let house = houses(&b)[0];
    b.teleport_unit(0, Vec2::new(420.0, 60.0), Vec2::Y);
    b.teleport_unit(1, Vec2::new(420.0, 520.0), Vec2::Y);
    b.run_ticks(1);
    // Nobody turns guns on his own castle, and nobody breaks down its walls.
    assert!(!b.can_assault(2, house as u16) && !b.can_assault(1, 0));
    b.issue(1, Command::Assault { unit: 1, piece: house as u16, run: true }).unwrap();
    let mut s = 0;
    while pieces(&mut b)[house].stands() && s < 400 {
        b.run_ticks(20);
        s += 1;
    }
    println!("burnt down after {s} s, {} left", b.units[1].alive);
    assert!(s < 400 && b.units[1].alive > 100);
}

#[test]
fn a_burning_castle_replays_exactly() {
    let run = || {
        let map = town(&[(Building::Barracks, 420.0, 540.0), (Building::Stable, 444.0, 540.0)], (0.5, 0.3));
        let mut b = battle(map, &["yari_ashigaru", "yumi_ashigaru"], &["katana_samurai"], Weather::Clear, TimeOfDay::Day, 11);
        let h = houses(&b)[0];
        pieces(&mut b)[h].fire = 0.6;
        b.teleport_unit(2, Vec2::new(420.0, 520.0), Vec2::NEG_Y);
        b.run_ticks(20 * 90);
        b.state_hash()
    };
    assert_eq!(run(), run());
}
