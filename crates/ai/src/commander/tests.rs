//! Behaviour tests for the commander. These drive a real `Battle`, so they
//! check decisions end to end rather than individual formulas.
use super::*;
use crate::test_util::*;

fn ai(side: u8, difficulty: Difficulty) -> AiCommander {
    AiCommander::new(side, AiConfig { cheat_vision: true, ..AiConfig::new(difficulty) }, 7)
}

/// Run both AIs for `ticks`, returning every command side 0 issued.
fn run(b: &mut Battle, ais: &mut [AiCommander; 2], ticks: u64) -> Vec<Command> {
    let mut issued = Vec::new();
    for _ in 0..ticks {
        for a in ais.iter_mut() {
            for c in a.think(b) {
                if a.side == 0 {
                    issued.push(c.clone());
                }
                let _ = b.issue(a.side, c);
            }
        }
        b.step();
    }
    issued
}

const MIXED: &[&str] =
    &["yari_ashigaru", "yari_ashigaru", "katana_samurai", "naginata_samurai", "yumi_ashigaru", "yari_cavalry", "bow_cavalry", "hatamoto"];

#[test]
fn roles_follow_unit_class_with_one_reserve() {
    let b = battle(flat_map(), MIXED, &["yari_ashigaru"], 1);
    let mut a = ai(0, Difficulty::Normal);
    a.assign_roles(&b);
    let role = |id: &str| {
        let u = b.units.iter().find(|u| u.side == 0 && b.defs.defs[u.def].id == id).unwrap();
        a.role_of(u.id).unwrap()
    };
    assert_eq!(role("yumi_ashigaru"), Role::Missile);
    assert_eq!(role("yari_cavalry"), Role::Cavalry);
    assert_eq!(role("bow_cavalry"), Role::HorseArcher);
    assert_eq!(role("hatamoto"), Role::General);
    // Four melee units: the strongest one is held back.
    let reserves: Vec<UnitId> = b.units.iter().filter(|u| u.side == 0 && a.role_of(u.id) == Some(Role::Reserve)).map(|u| u.id).collect();
    assert_eq!(reserves.len(), 1);
    let power = |id: UnitId| b.defs.defs[b.units[id as usize].def].power();
    let strongest_melee = b
        .units
        .iter()
        .filter(|u| u.side == 0 && matches!(a.role_of(u.id), Some(Role::Line | Role::Reserve)))
        .map(|u| power(u.id))
        .fold(0.0, f32::max);
    assert_eq!(power(reserves[0]), strongest_melee);
}

#[test]
fn hard_keeps_a_bigger_reserve_for_big_armies() {
    let foot = ["yari_ashigaru"; 8];
    let b = battle(flat_map(), &foot, &["yari_ashigaru"], 1);
    let count = |d| {
        let mut a = ai(0, d);
        a.assign_roles(&b);
        b.units.iter().filter(|u| a.role_of(u.id) == Some(Role::Reserve)).count()
    };
    assert_eq!(count(Difficulty::Normal), 1);
    assert_eq!(count(Difficulty::Hard), 2);
}

#[test]
fn small_armies_keep_no_reserve() {
    let b = battle(flat_map(), &["yari_ashigaru", "katana_samurai", "yumi_ashigaru"], &["yari_ashigaru"], 1);
    let mut a = ai(0, Difficulty::Hard);
    a.assign_roles(&b);
    assert!(b.units.iter().all(|u| a.role_of(u.id) != Some(Role::Reserve)));
}

#[test]
fn silent_during_deployment() {
    let b = battle(flat_map(), MIXED, MIXED, 1);
    assert!(ai(0, Difficulty::Hard).think(&b).is_empty());
}

#[test]
fn thinks_only_at_its_reaction_interval() {
    let mut b = started(battle(flat_map(), MIXED, MIXED, 1));
    let mut a = ai(0, Difficulty::Normal);
    assert!(!a.think(&b).is_empty(), "first decision gives orders");
    let interval = Difficulty::Normal.think_interval();
    for _ in 1..interval {
        b.step();
        assert!(a.think(&b).is_empty(), "no decision before tick {interval} (tick {})", b.tick);
    }
}

#[test]
fn same_seed_same_decisions() {
    let go = || {
        let mut b = started(battle(flat_map(), MIXED, MIXED, 3));
        let mut ais = [ai(0, Difficulty::Hard), ai(1, Difficulty::Normal)];
        let cmds = run(&mut b, &mut ais, 600);
        (cmds, b.state_hash())
    };
    let (c1, h1) = go();
    let (c2, h2) = go();
    assert!(!c1.is_empty());
    assert_eq!(c1, c2);
    assert_eq!(h1, h2);
}

#[test]
fn missile_heavy_army_deploys_on_high_ground() {
    let archers = &["yumi_ashigaru", "yumi_ashigaru", "yumi_samurai", "yari_ashigaru", "yari_ashigaru"];
    let mut b = battle(hill_map(), archers, &["katana_samurai"; 4], 1);
    let mut a = ai(0, Difficulty::Normal);
    a.deploy(&mut b);
    let Plan::HoldHighGround { pos } = a.plan else { panic!("plan was {:?}", a.plan) };
    assert!(b.terrain.height_at(pos) > b.terrain.height_at(Vec2::new(600.0, 100.0)) + 10.0, "hill top chosen");
    assert!(b.in_deploy_zone(0, pos));
}

#[test]
fn melee_army_does_not_sit_on_the_hill() {
    let mut b = battle(hill_map(), &["katana_samurai"; 4], &["katana_samurai"; 4], 1);
    let mut a = ai(0, Difficulty::Normal);
    a.deploy(&mut b);
    assert_eq!(a.plan, Plan::AdvanceInLine);
}

/// Archer-heavy army facing a melee army on open ground: on first sight of
/// the enemy, Normal switches to a missile defence; Easy never does.
#[test]
fn archers_stand_and_shoot_on_normal_but_not_easy() {
    let archers = &["yumi_ashigaru", "yumi_ashigaru", "yumi_samurai", "yari_ashigaru", "yari_ashigaru"];
    let plan_after = |d| {
        let mut b = started(battle(flat_map(), archers, &["katana_samurai"; 4], 1));
        let mut ais = [ai(0, d), ai(1, Difficulty::Normal)];
        run(&mut b, &mut ais, d.think_interval() * 3 + 1);
        ais[0].plan
    };
    assert!(matches!(plan_after(Difficulty::Normal), Plan::MissileDefence { .. }), "{:?}", plan_after(Difficulty::Normal));
    assert_eq!(plan_after(Difficulty::Easy), Plan::AdvanceInLine);
}

#[test]
fn slot_deep_in_forest_stays_put() {
    // Beyond the 45 m search there is no better ground to offer.
    let b = battle(MapDef::test_field(), &["yari_ashigaru"], &["yari_ashigaru"], 1);
    let deep = Vec2::new(600.0, 400.0);
    assert_eq!(ai(0, Difficulty::Normal).clear_ground(&b, deep, Vec2::Y), b.terrain.nearest_passable(deep));
}

#[test]
fn formation_slots_avoid_forest_except_on_easy() {
    let b = battle(MapDef::test_field(), &["yari_ashigaru"], &["yari_ashigaru"], 1);
    // Just inside the southern edge of the test field's wood (centre
    // (600, 400), radius 60): open ground is within the AI's 45 m search.
    let wood = Vec2::new(600.0, 350.0);
    assert_eq!(b.terrain.kind_at(wood), TerrainKind::Forest);
    let slot = |d| ai(0, d).clear_ground(&b, wood, Vec2::Y);
    assert_ne!(b.terrain.kind_at(slot(Difficulty::Normal)), TerrainKind::Forest);
    assert_eq!(b.terrain.kind_at(slot(Difficulty::Easy)), TerrainKind::Forest);
}

#[test]
fn orders_target_only_existing_units() {
    let mut b = started(battle(flat_map(), MIXED, MIXED, 5));
    let mut ais = [ai(0, Difficulty::Hard), ai(1, Difficulty::Hard)];
    for c in run(&mut b, &mut ais, 2000) {
        if let Some(u) = c.unit() {
            assert_eq!(b.units[u as usize].side, 0, "{c:?} orders an enemy unit");
        }
        if let Command::Attack { target, .. } = c {
            assert_eq!(b.units[target as usize].side, 1, "{c:?} attacks a friend");
        }
    }
}

#[test]
fn searches_the_map_for_an_enemy_who_is_not_where_expected() {
    // By night, an enemy who stays in a far corner is out of sight
    // from where they were expected and from the centre.
    let mut b = battle(flat_map(), &["yari_ashigaru", "yari_ashigaru"], &["yari_ashigaru"], 1);
    b.setup.time_of_day = TimeOfDay::Night;
    b.setup.time_limit_s = 3600.0;
    let corner = Vec2::new(60.0, b.terrain.depth() - 40.0);
    let enemy = b.units.iter().find(|u| u.side == 1).unwrap().id;
    b.issue(1, Command::Deploy { unit: enemy, pos: corner, facing: -Vec2::Y, files: Some(20) }).unwrap();
    let mut b = started(b);
    let mut a = AiCommander::new(0, AiConfig::new(Difficulty::Normal), 7);
    while !b.visible[0][enemy as usize] {
        for c in a.think(&b) {
            let _ = b.issue(0, c);
        }
        b.step();
        assert!(b.phase == Phase::Battle, "never found them; searching {:?}, line at {:?}", a.searching, a.line_anchor);
    }
    assert!(a.searching.is_some_and(|tried| tried > 1), "found too easily for this test: {:?}", a.searching);
}

/// Side 0's AI against an enemy without orders, with side `attacker` attacking.
fn alone(map: MapDef, units: &[&str], attacker: Option<u8>) -> (Battle, AiCommander) {
    let mut b = battle(map, units, &["yari_ashigaru"; 4], 1);
    b.setup.attacker = attacker;
    b.setup.time_limit_s = 1200.0;
    let mut a = ai(0, Difficulty::Hard);
    a.deploy(&mut b);
    (started(b), a)
}

fn step(b: &mut Battle, a: &mut AiCommander) {
    for c in a.think(b) {
        let _ = b.issue(a.side, c);
    }
    b.step();
}

fn line_y(b: &Battle) -> f32 {
    let ys: Vec<f32> = b.units.iter().filter(|u| u.side == 0).map(|u| u.centroid.y).collect();
    ys.iter().sum::<f32>() / ys.len() as f32
}

#[test]
fn a_defender_stays_and_an_attacker_comes() {
    let marched = |attacker| {
        let (mut b, mut a) = alone(flat_map(), &["yari_ashigaru"; 4], attacker);
        let from = line_y(&b);
        for _ in 0..20 * 150 {
            step(&mut b, &mut a);
        }
        line_y(&b) - from
    };
    assert!(marched(Some(1)).abs() < 20.0, "the defender left its position: {}", marched(Some(1)));
    assert!(marched(Some(0)) > 80.0, "the attacker stayed: {}", marched(Some(0)));
}

#[test]
fn the_role_decides_who_takes_the_hill() {
    // Swordsmen wouldn't wait on a hill, nor archers leave one, but for their roles.
    let (_, defender) = alone(hill_map(), &["katana_samurai"; 4], Some(1));
    assert!(matches!(defender.plan, Plan::HoldPosition { .. }), "{:?}", defender.plan);
    let archers = &["yumi_ashigaru", "yumi_ashigaru", "yumi_samurai", "yari_ashigaru", "yari_ashigaru"];
    let (_, attacker) = alone(hill_map(), archers, Some(0));
    assert_eq!(attacker.plan, Plan::AdvanceInLine);
}

#[test]
fn a_defender_is_not_lured_away() {
    let (mut b, mut a) = alone(flat_map(), &["yari_ashigaru"; 4], Some(1));
    let from = line_y(&b);
    let bait = b.units.iter().find(|u| u.side == 1).unwrap().id;
    let near = Vec2::new(b.terrain.width() * 0.5, from + 210.0);
    b.issue(1, Command::Move { unit: bait, dest: near, facing: None, files: None, run: false }).unwrap();
    for _ in 0..20 * 400 {
        step(&mut b, &mut a);
    }
    assert!(b.units[bait as usize].centroid.distance(near) < 30.0, "the bait is in place");
    assert!((line_y(&b) - from).abs() < 20.0, "lured away");
}

#[test]
fn an_attacker_gathers_out_of_range_and_goes_in_together() {
    let (mut b, mut a) = alone(flat_map(), &["yari_ashigaru"; 4], Some(0));
    // As it was when the order to go in was given.
    let mut state = Vec::new();
    while !a.engaged {
        let nearest = |u: &Unit| b.units.iter().filter(|e| e.side == 1).map(|e| e.centroid.distance(u.centroid)).fold(f32::MAX, f32::min);
        state = b.units.iter().filter(|u| u.side == 0).map(|u| (u.marching, nearest(u))).collect();
        step(&mut b, &mut a);
        assert!(b.phase == Phase::Battle, "never attacked");
    }
    assert!(state.iter().all(|&(marching, distance)| !marching && distance > 170.0), "not gathered: {state:?}");
    while !b.units.iter().any(|u| u.in_melee) {
        step(&mut b, &mut a);
        assert!(b.phase == Phase::Battle, "never got there");
    }
    let ys = b.units.iter().filter(|u| a.role_of(u.id) == Some(Role::Line)).map(|u| u.centroid.y);
    let (first, last) = ys.fold((f32::MIN, f32::MAX), |(hi, lo), y| (hi.max(y), lo.min(y)));
    assert!(first - last < 60.0, "strung out over {} m", first - last);
}

#[test]
fn an_attacker_finds_a_defender_hidden_by_fog() {
    // In the corner of their zone, out of sight from the zone's centre.
    let mut b = battle(flat_map(), &["yari_ashigaru"; 3], &["yari_ashigaru"], 1);
    b.setup.weather = Weather::Fog;
    b.setup.attacker = Some(0);
    b.setup.time_limit_s = 1200.0;
    let enemy = b.units.iter().find(|u| u.side == 1).unwrap().id;
    let corner = Vec2::new(b.terrain.width() - 60.0, b.terrain.depth() - 60.0);
    b.issue(1, Command::Deploy { unit: enemy, pos: corner, facing: -Vec2::Y, files: Some(20) }).unwrap();
    let mut b = started(b);
    let mut a = AiCommander::new(0, AiConfig::new(Difficulty::Normal), 7);
    while !b.units[enemy as usize].in_melee {
        step(&mut b, &mut a);
        assert!(b.phase == Phase::Battle, "never found them; searching {:?}, line at {:?}", a.searching, a.line_anchor);
    }
}

const HAMMER: &[&str] =
    &["yari_ashigaru", "yari_ashigaru", "yari_ashigaru", "yari_ashigaru", "yari_ashigaru", "yari_cavalry", "yari_cavalry", "yari_cavalry"];

/// Side 0's AI plays until `until`, with every enemy in place without orders.
fn play_until(b: &mut Battle, a: &mut AiCommander, mut until: impl FnMut(&Battle, &AiCommander) -> bool) {
    while !until(b, a) {
        step(b, a);
        assert!(b.phase == Phase::Battle, "never happened; {:?} {:?}", a.outcomes, a.thoughts);
    }
}

#[test]
fn cavalry_waits_for_the_line_and_then_strikes_together() {
    let (mut b, mut a) = alone(flat_map(), HAMMER, Some(0));
    let horse: Vec<usize> = b.units.iter().filter(|u| a.role_of(u.id) == Some(Role::Cavalry)).map(|u| u.id as usize).collect();
    assert_eq!(horse.len(), 3);
    play_until(&mut b, &mut a, |_, a| a.manoeuvre.as_ref().is_some_and(|m| m.goal == Goal::HammerAndAnvil));
    play_until(&mut b, &mut a, |b, a| {
        let striking = a.manoeuvre.as_ref().is_some_and(|m| m.step() == crate::htn::Step::Strike);
        assert!(striking || horse.iter().all(|&i| !b.units[i].in_melee), "went in before the line");
        striking
    });
    assert!(b.units.iter().any(|u| u.side == 0 && u.in_melee && a.role_of(u.id) == Some(Role::Line)), "the line has them pinned");
    // All at the same enemy, at the gallop.
    play_until(&mut b, &mut a, |b, _| horse.iter().all(|&i| matches!(b.units[i].order, Order::Attack { .. })));
    let targets: Vec<Order> = horse.iter().map(|&i| b.units[i].order.clone()).collect();
    assert!(targets.iter().all(|o| *o == targets[0]), "{targets:?}");
}

#[test]
fn units_go_back_to_their_role_when_a_manoeuvre_fails() {
    let (mut b, mut a) = alone(flat_map(), HAMMER, Some(0));
    play_until(&mut b, &mut a, |_, a| a.manoeuvre.is_some());
    let had: Vec<UnitId> = b.units.iter().filter(|u| a.claimed(u.id)).map(|u| u.id).collect();
    let role = a.role_of(had[0]).unwrap();
    assert!(a.own(&b, role).iter().all(|u| !had.contains(&u.id)), "no unit takes orders from two sides");
    // Their way takes them for ever.
    a.p.place_s = -1000.0;
    play_until(&mut b, &mut a, |_, a| a.manoeuvre.is_none());
    assert_eq!(a.outcomes.len(), 1);
    assert!(had.iter().all(|&id| a.own(&b, role).iter().any(|u| u.id == id)));
}

#[test]
fn nobody_gets_two_orders_at_once() {
    let mut b = started(battle(flat_map(), MIXED, MIXED, 5));
    let mut ais = [ai(0, Difficulty::Hard), ai(1, Difficulty::Hard)];
    for _ in 0..6000 {
        for a in ais.iter_mut() {
            let cmds = a.think(&b);
            let mut moved: Vec<UnitId> = cmds
                .iter()
                .filter(|c| matches!(c, Command::Move { .. } | Command::Attack { .. }))
                .filter_map(|c| c.unit())
                .filter(|&u| a.claimed(u))
                .collect();
            let n = moved.len();
            moved.sort();
            moved.dedup();
            assert_eq!(moved.len(), n, "{cmds:?}");
            for c in cmds {
                let _ = b.issue(a.side, c);
            }
        }
        b.step();
        if b.phase != Phase::Battle {
            break;
        }
    }
}

#[test]
fn easy_doesnt_try_manoeuvres() {
    let (b, mut a) = alone(flat_map(), HAMMER, Some(0));
    a.cfg.difficulty = Difficulty::Easy;
    a.line_anchor = Some(Vec2::new(600.0, 500.0));
    let view = SideView::new(&b, 0, true);
    a.consider_manoeuvre(&b, &view);
    assert!(a.manoeuvre.is_none());
}

#[test]
fn hard_archers_stop_and_shoot_as_soon_as_they_can() {
    let mut b = battle(flat_map(), &["yumi_ashigaru"; 3], &["yari_ashigaru"; 2], 1);
    b.setup.attacker = Some(0);
    let mut b = started(b);
    let mut a = ai(0, Difficulty::Hard);
    let shooter = loop {
        if let Some(u) = b.units.iter().find(|u| u.side == 0 && u.missile_target.is_some()) {
            break u.id as usize;
        }
        step(&mut b, &mut a);
        assert!(b.phase == Phase::Battle, "never shot");
    };
    let range = b.defs.defs[b.units[shooter].def].missile.as_ref().unwrap().range;
    let gap = b.units.iter().filter(|u| u.side == 1).map(|u| u.centroid.distance(b.units[shooter].centroid)).fold(f32::MAX, f32::min);
    assert!(gap > range * 0.8, "went as close as {gap} m");
    for _ in 0..20 * 5 {
        step(&mut b, &mut a);
    }
    assert!(!b.units[shooter].marching, "still walking");
}

#[test]
fn units_that_fled_gather_before_they_go_back() {
    let (mut b, mut a) = alone(flat_map(), &["yari_ashigaru"; 6], Some(0));
    step(&mut b, &mut a);
    let gone = b.units.iter().find(|u| u.side == 0).unwrap().id;
    b.units[gone as usize].morale_state = MoraleState::Routing;
    for _ in 0..20 {
        for c in a.think(&b) {
            assert_ne!(c.unit(), Some(gone), "{c:?}");
        }
        b.tick += 1;
    }
    assert!(a.regrouping(gone));
    // One of six is enough to go back, once it is itself again.
    let u = &mut b.units[gone as usize];
    (u.morale_state, u.fatigue) = (MoraleState::Steady, 0.0);
    for _ in 0..20 {
        a.think(&b);
        b.tick += 1;
    }
    assert!(!a.regrouping(gone));
    // Normal knows nothing of this.
    let mut n = ai(0, Difficulty::Normal);
    b.units[gone as usize].morale_state = MoraleState::Routing;
    n.think(&b);
    assert!(!n.regrouping(gone));
}

#[test]
fn everyone_gets_an_enemy_he_is_allowed_and_helps_where_it_counts() {
    let mut b = battle(flat_map(), &["yari_ashigaru"; 3], &["yari_ashigaru"; 2], 1);
    for (id, (x, y, facing)) in
        [(280.0, 200.0, Vec2::Y), (300.0, 200.0, Vec2::Y), (320.0, 200.0, Vec2::Y), (280.0, 260.0, -Vec2::Y), (320.0, 260.0, -Vec2::Y)]
            .into_iter()
            .enumerate()
    {
        (b.units[id].centroid, b.units[id].facing) = (Vec2::new(x, y), facing);
    }
    let a = ai(0, Difficulty::Hard);
    let view = SideView::new(&b, 0, true);
    let units: Vec<&Unit> = b.units.iter().filter(|u| u.side == 0).collect();
    let orders = a.share_out(&b, &view, &units, |_, _| true);
    assert_eq!(orders.len(), 3);
    assert_eq!(orders.values().collect::<BTreeSet<_>>().len(), 2, "one of them is left alone: {orders:?}");
    let orders = a.share_out(&b, &view, &units, |_, e| e.id == 3);
    assert!(orders.values().all(|e| *e == 3), "{orders:?}");
    assert!(a.share_out(&b, &view, &units, |_, _| false).is_empty());
}

#[test]
fn a_defender_pulls_back_but_stays_at_its_position() {
    let units = &["yari_ashigaru"; 4];
    let mut b = battle(flat_map(), units, &["yumi_ashigaru"; 3], 1);
    b.setup.attacker = Some(1);
    b.setup.time_limit_s = 1200.0;
    let mut a = ai(0, Difficulty::Hard);
    a.deploy(&mut b);
    let mut b = started(b);
    step(&mut b, &mut a);
    let position = a.plan.holds().expect("a defender holds its position");
    // Archers walk up close and shoot; our side is told to keep out of it.
    for e in 0..3 {
        let e = b.units.iter().filter(|u| u.side == 1).nth(e).unwrap().id;
        let dest = b.units[e as usize].centroid.with_y(position.y + 110.0);
        b.issue(1, Command::Move { unit: e, dest, facing: Some(-Vec2::Y), files: None, run: false }).unwrap();
    }
    let mut shot_at = false;
    for _ in 0..20 * 900 {
        a.force(Some(Stance::Back), u64::MAX);
        step(&mut b, &mut a);
        shot_at |= b.units.iter().any(|u| u.side == 0 && u.under_fire > 0.0);
        for u in b.units.iter().filter(|u| u.side == 0 && u.is_active() && !a.regrouping(u.id)) {
            let far = u.centroid.distance(position);
            assert!(far < a.line_half_width(&b).max(80.0) + 40.0, "{far} m from the position");
        }
    }
    assert!(shot_at, "nobody was shot at");
}

#[test]
fn only_defenders_listen_to_the_judge() {
    for attacker in [0, 1] {
        let (mut b, mut a) = alone(flat_map(), &["yari_ashigaru"; 4], Some(attacker));
        step(&mut b, &mut a);
        a.force(None, 0);
        a.consider_stance(&b, &SideView::new(&b, 0, true));
        assert_eq!(a.stance_until > 0, attacker == 1);
    }
}
