//! Behaviour tests for the commander. These drive a real `Battle`, so they
//! check decisions end to end rather than individual formulas.
use super::*;
use crate::test_util::*;

fn ai(side: u8, difficulty: Difficulty) -> AiCommander {
    AiCommander::new(side, AiConfig { difficulty, cheat_vision: true }, 7)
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
    let mut a = AiCommander::new(0, AiConfig { difficulty: Difficulty::Normal, cheat_vision: false }, 7);
    while !b.visible[0][enemy as usize] {
        for c in a.think(&b) {
            let _ = b.issue(0, c);
        }
        b.step();
        assert!(b.phase == Phase::Battle, "never found them; searching {:?}, line at {:?}", a.searching, a.line_anchor);
    }
    assert!(a.searching.is_some_and(|tried| tried > 1), "found too easily for this test: {:?}", a.searching);
}
