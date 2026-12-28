//! Whole battles on open water: that ships sail, shoot, burn, board and sink as
//! they should, and that the same battle twice is the same battle.
use naval_core::replay::{NavalReplay, NavalReplayPlayer};
use naval_core::*;

fn fleet(ships: &[&str]) -> FleetSetup {
    FleetSetup { name: "Fleet".into(), color: [1.0, 0.0, 0.0], ships: ships.iter().map(|s| s.to_string()).collect() }
}

fn battle(a: &[&str], b: &[&str]) -> NavalBattle {
    on(SeaMap::open(1200.0, 1200.0), a, b)
}

fn on(map: SeaMap, a: &[&str], b: &[&str]) -> NavalBattle {
    let setup = NavalSetup {
        map,
        fleets: [fleet(a), fleet(b)],
        seed: 7,
        weather: Weather::Clear,
        time_of_day: TimeOfDay::Day,
        time_limit_s: 0.0,
        attacker: None,
    };
    NavalBattle::new(setup, ShipLibrary::builtin())
}

fn start(b: &mut NavalBattle) {
    b.issue(0, NavalCommand::StartBattle).unwrap();
}

/// Runs until something holds; how many seconds that took.
fn until(b: &mut NavalBattle, seconds: u32, mut done: impl FnMut(&NavalBattle) -> bool) -> f32 {
    let from = b.time_s();
    for _ in 0..seconds * TICK_HZ {
        b.step();
        if done(b) {
            return b.time_s() - from;
        }
    }
    panic!(
        "not within {seconds} s: {:#?}",
        b.ships.iter().map(|s| (&s.name, s.pos, s.fate, s.order, s.hull, s.fire, s.crew, s.aboard, s.morale)).collect::<Vec<_>>()
    );
}

/// Puts a ship at `off` from the first one, to stay there.
fn anchor(b: &mut NavalBattle, ship: usize, off: Vec2) {
    let at = b.ships[0].pos + off;
    (b.ships[ship].pos, b.ships[ship].post) = (at, at);
}

fn hold_fire(b: &mut NavalBattle) {
    for s in 0..b.ships.len() as u32 {
        let side = b.ships[s as usize].side;
        b.issue(side, NavalCommand::FireAtWill { ship: s, on: false }).unwrap();
    }
}

#[test]
fn a_fleet_is_drawn_up_where_it_should_be() {
    let b = battle(&["atakebune", "sekibune", "sekibune", "kobaya", "kobaya", "kobaya", "kobaya", "kobaya", "kobaya"], &["kobaya"]);
    let (lo, hi) = b.map().deploy_zone(0);
    for s in b.ships.iter().filter(|s| s.side == 0) {
        assert!(s.pos.cmpge(lo).all() && s.pos.cmple(hi).all(), "{} at {}", s.name, s.pos);
    }
    for i in 0..9 {
        for j in i + 1..9 {
            assert!(b.gap(i, j) > 3.0, "{i} and {j} are {} apart", b.gap(i, j));
        }
    }
    assert!(b.ships[0].flagship && !b.ships[1].flagship);
}

#[test]
fn a_ship_goes_where_it_is_told_and_lies_as_told() {
    for id in ["kobaya", "tekkosen"] {
        let mut b = battle(&[id], &["kobaya"]);
        hold_fire(&mut b);
        start(&mut b);
        let dest = Vec2::new(300.0, 400.0);
        b.issue(0, NavalCommand::Move { ship: 0, dest, facing: Some(Vec2::X), queue: false }).unwrap();
        until(&mut b, 600, |b| b.ships[0].order == Order::Idle);
        assert!(b.ships[0].pos.distance(dest) < 6.0 && b.ships[0].facing.x > 0.98, "{id}: {} {}", b.ships[0].pos, b.ships[0].facing);
    }
}

#[test]
fn big_ships_turn_wide_and_rowers_tire() {
    let turning = |id: &str| {
        let mut b = battle(&[id], &["kobaya"]);
        start(&mut b);
        let p = b.ships[0].pos;
        b.issue(0, NavalCommand::Move { ship: 0, dest: p - Vec2::Y * 180.0, facing: None, queue: false }).unwrap();
        until(&mut b, 200, |b| b.ships[0].facing.y < -0.95)
    };
    let (small, big) = (turning("kobaya"), turning("atakebune"));
    assert!(big > small * 2.0, "{small} s against {big} s");

    let mut b = battle(&["sekibune"], &["kobaya"]);
    start(&mut b);
    b.issue(0, NavalCommand::SetRowHard { ship: 0, on: true }).unwrap();
    b.issue(0, NavalCommand::Move { ship: 0, dest: Vec2::new(150.0, 1100.0), facing: None, queue: false }).unwrap();
    b.run_ticks(20 * 20);
    let fresh = b.ships[0].way.x;
    b.run_ticks(20 * 110);
    let s = &b.ships[0];
    assert!(fresh > 3.4 && s.stamina < 0.1 && s.way.x < fresh * 0.85, "{fresh} then {} with {}", s.way.x, s.stamina);
}

#[test]
fn the_current_carries_and_the_sail_pulls() {
    let mut m = SeaMap::open(1200.0, 1200.0);
    m.currents = vec![Current { points: vec![(0.0, 200.0), (1200.0, 200.0)], width: 600.0, speed: 1.5 }];
    m.wind = (0.0, 1.0);
    let mut b = on(m, &["sekibune", "sekibune"], &["kobaya"]);
    hold_fire(&mut b);
    b.issue(0, NavalCommand::SetSail { ship: 0, on: true }).unwrap();
    start(&mut b);
    for ship in 0..2 {
        let dest = Vec2::new(b.ships[ship as usize].pos.x, 1100.0);
        b.issue(0, NavalCommand::Move { ship, dest, facing: None, queue: false }).unwrap();
    }
    let x = b.ships[0].pos.x;
    b.run_ticks(20 * 50);
    assert!(b.ships[0].pos.x > x + 5.0, "drifts east");
    assert!(b.ships[0].pos.y > b.ships[1].pos.y + 20.0, "sails faster: {} {}", b.ships[0].pos, b.ships[1].pos);
}

#[test]
fn deep_ships_go_round_a_shoal_that_small_ones_cross() {
    let mut m = SeaMap::open(1200.0, 1200.0);
    m.shoals = vec![Shoal { x: 600.0, y: 600.0, radius: 200.0, depth: 1.8 }];
    for (id, crosses) in [("kobaya", true), ("atakebune", false)] {
        let mut b = on(m.clone(), &[id], &["kobaya"]);
        hold_fire(&mut b);
        b.issue(0, NavalCommand::Deploy { ship: 0, pos: Vec2::new(600.0, 200.0), facing: Vec2::Y }).unwrap();
        start(&mut b);
        b.ships[1].pos = Vec2::new(100.0, 1100.0);
        b.issue(0, NavalCommand::Move { ship: 0, dest: Vec2::new(600.0, 1000.0), facing: None, queue: false }).unwrap();
        let mut off = 0.0f32;
        let mut grounded = false;
        until(&mut b, 900, |b| {
            off = off.max((b.ships[0].pos.x - 600.0).abs());
            grounded |= b.ships[0].aground;
            b.ships[0].order == Order::Idle
        });
        assert!(!grounded, "{id} ran aground");
        assert_eq!(off < 60.0, crosses, "{id} went {off} m out of its way");
    }
}

#[test]
fn a_boarding_party_takes_a_weaker_ship() {
    let mut b = battle(&["sekibune"], &["kobaya", "kobaya"]);
    start(&mut b);
    anchor(&mut b, 1, Vec2::new(30.0, 120.0));
    b.issue(0, NavalCommand::Attack { ship: 0, target: 1, board: true, queue: false }).unwrap();
    let mut seen = (false, false);
    until(&mut b, 300, |b| {
        seen.0 |= b.events.iter().any(|e| matches!(e, NavalEvent::Grappled { by: 0, ship: 1 }));
        seen.1 |= b.events.iter().any(|e| matches!(e, NavalEvent::Boarded { by: 0, ship: 1 }));
        b.ships[1].fate != Fate::Afloat
    });
    assert_eq!((seen, b.ships[1].fate), ((true, true), Fate::Taken(0)));
}

#[test]
fn boarders_go_home_after_taking_a_ship() {
    // The second enemy keeps the battle going.
    let mut b = battle(&["sekibune"], &["kobaya", "kobaya"]);
    hold_fire(&mut b);
    start(&mut b);
    anchor(&mut b, 1, Vec2::new(12.0, 40.0));
    // Nothing to shoot with, or there would be nobody left to board.
    b.men.iter_mut().for_each(|m| m.ammo = 0);
    b.issue(0, NavalCommand::Attack { ship: 0, target: 1, board: true, queue: false }).unwrap();
    until(&mut b, 300, |b| b.ships[1].fate == Fate::Taken(0));
    until(&mut b, 60, |b| b.grapples.is_empty());
    assert_eq!(b.ships[1].aboard, [0, 0]);
    assert!(b.ships[0].aboard[0] == b.ships[0].crew && b.ships[0].prizes == 1);
}

#[test]
fn fire_sinks_wood_but_not_iron() {
    let burns = |id: &str| {
        let mut b = battle(&["kobaya"], &[id, "kobaya"]);
        hold_fire(&mut b);
        start(&mut b);
        b.ships[1].fire = 0.45;
        b.run_ticks(20 * 240);
        b.ships[1].hull / b.ships[1].hull_max
    };
    let (wood, iron) = (burns("sekibune"), burns("tekkosen"));
    assert!(wood < 0.6 && iron > 0.9, "wood {wood}, iron {iron}");
}

#[test]
fn a_ship_that_goes_down_leaves_men_in_the_water() {
    let mut b = battle(&["kobaya", "kobaya"], &["kobaya"]);
    hold_fire(&mut b);
    start(&mut b);
    b.ships[0].hull = 0.0;
    until(&mut b, 40, |b| b.ships[0].fate == Fate::Sunk);
    assert!(b.men.iter().any(|m| matches!(m.state, ManState::Overboard(_))));
    assert_eq!(b.ships[0].crew, 0);
    b.run_ticks(20 * 120);
    assert!(b.men.iter().filter(|m| m.home == 0).all(|m| matches!(m.state, ManState::Drowned | ManState::Safe | ManState::Dead)));
}

#[test]
fn guns_only_fire_over_their_own_rail() {
    let mut b = battle(&["atakebune"], &["atakebune"]);
    start(&mut b);
    anchor(&mut b, 1, Vec2::new(60.0, 0.0));
    b.run_ticks(20 * 9);
    let fired: Vec<f32> = b
        .men
        .iter()
        .filter(|m| m.side == 0 && m.arm == Arm::Gun && m.ammo < b.lib.rules.gun_ammo)
        .map(|m| b.deck_of(0).stations[m.station as usize].3)
        .collect();
    assert!(!fired.is_empty() && fired.iter().all(|&rail| rail >= 0.0), "a gunner on the port side fired to starboard: {fired:?}");
}

#[test]
fn orders_are_checked() {
    use NavalCommandError::*;
    let mut b = battle(&["kobaya", "kobaya"], &["kobaya"]);
    let go = |ship| NavalCommand::Move { ship, dest: Vec2::splat(500.0), facing: None, queue: false };
    assert_eq!(b.issue(0, go(9)), Err(NoSuchShip));
    assert_eq!(b.issue(0, go(2)), Err(NotYourShip));
    assert_eq!(b.issue(0, NavalCommand::Attack { ship: 0, target: 1, board: false, queue: false }), Err(BadTarget));
    assert_eq!(b.issue(0, NavalCommand::Deploy { ship: 0, pos: Vec2::splat(700.0), facing: Vec2::Y }), Err(OutsideDeployment));
    assert_eq!(b.issue(0, NavalCommand::Drum { ship: 1 }), Err(NotReady));
    start(&mut b);
    assert_eq!(b.issue(0, NavalCommand::StartBattle), Err(WrongPhase));
    assert_eq!(b.issue(0, NavalCommand::Deploy { ship: 0, pos: b.ships[0].pos, facing: Vec2::Y }), Err(WrongPhase));
}

#[test]
fn queued_orders_follow_each_other() {
    let mut b = battle(&["kobaya"], &["kobaya"]);
    hold_fire(&mut b);
    start(&mut b);
    let p = b.ships[0].pos;
    let turns = [p + Vec2::new(100.0, 0.0), p + Vec2::new(100.0, 100.0)];
    for (k, dest) in turns.into_iter().enumerate() {
        b.issue(0, NavalCommand::Move { ship: 0, dest, facing: None, queue: k > 0 }).unwrap();
    }
    b.step();
    assert_eq!(b.ships[0].queue.len(), 1);
    let mut first = false;
    until(&mut b, 200, |b| {
        first |= b.ships[0].pos.distance(turns[0]) < 16.0;
        b.ships[0].order == Order::Idle
    });
    assert!(first && b.ships[0].pos.distance(turns[1]) < 7.0);
}

/// Everyone at the nearest enemy, half of them to board.
fn brawl(seed: u64) -> NavalBattle {
    let map = load("island_strait");
    let mut b =
        on(map, &["atakebune", "sekibune", "sekibune", "kobaya", "kobaya"], &["atakebune", "sekibune", "sekibune", "kobaya", "kobaya"]);
    b.reseed(seed);
    start(&mut b);
    for t in 0..20 * 900 {
        if t % 100 == 0 {
            for i in 0..b.ships.len() {
                let s = &b.ships[i];
                let near = |o: &&Ship| o.pos.distance_squared(s.pos);
                if let (true, Some(t)) =
                    (s.active(), b.ships.iter().filter(|o| o.side != s.side && o.in_the_fight()).min_by(|x, y| near(x).total_cmp(&near(y))))
                {
                    let cmd = NavalCommand::Attack { ship: s.id, target: t.id, board: i % 2 == 0, queue: false };
                    let side = s.side;
                    b.issue(side, cmd).unwrap();
                }
            }
        }
        b.step();
        for s in &b.ships {
            assert!(s.pos.is_finite() && s.way.is_finite() && (s.facing.length() - 1.0).abs() < 1e-3);
        }
        if b.phase == Phase::Ended {
            break;
        }
    }
    b
}

fn load(name: &str) -> SeaMap {
    let maps = content::load_sea_maps(&content::find_assets_dir());
    maps.into_iter().find(|m| m.0 == name).unwrap_or_else(|| panic!("no map {name}")).1
}

#[test]
fn a_battle_repeats_exactly_and_replays() {
    let (a, b) = (brawl(7), brawl(7));
    assert_eq!((a.tick, a.state_hash()), (b.tick, b.state_hash()));
    let replay = NavalReplay::from_battle(&a, &[BUILTIN_SHIPS.into(), BUILTIN_DECKS.into()]);
    let replay = NavalReplay::from_ron(&replay.to_ron()).unwrap();
    let (mut again, mut player) = NavalReplayPlayer::start(&replay).unwrap();
    again.reseed(7);
    assert!(player.run_to_end(&mut again), "{:x} is not {:x}", again.state_hash(), replay.final_hash);
}

/// The counters kept from tick to tick agree with the men themselves.
#[test]
fn nobody_is_counted_twice() {
    let b = brawl(3);
    let mut again = b.clone();
    again.muster_for_tests();
    for (x, y) in b.ships.iter().zip(&again.ships) {
        assert_eq!((x.crew, x.aboard), (y.crew, y.aboard), "{}", x.name);
    }
}

#[test]
fn every_scenario_can_be_fought() {
    let dir = content::find_assets_dir();
    let maps = content::load_sea_maps(&dir);
    let scenarios = content::load_naval_scenarios(&dir);
    assert!(maps.len() >= 3 && scenarios.len() >= 2);
    for (_, s) in scenarios {
        let map = maps.iter().find(|m| m.0 == s.map).expect("the scenario's map exists").1.clone();
        let b = NavalBattle::new(s.setup(map), ShipLibrary::builtin());
        assert_eq!(b.ships.len(), s.fleets.0.ships.len() + s.fleets.1.ships.len(), "{}: a ship type is unknown", s.name);
        for ship in &b.ships {
            assert!(b.sea.depth_at(ship.pos) > b.deck_of(ship.id).draught, "{} starts aground in {}", ship.name, s.name);
        }
    }
}
