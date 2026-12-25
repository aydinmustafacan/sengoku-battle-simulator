//! Units cross a deep river at its fords, however wide their front.
use sim_core::*;

#[test]
fn units_get_across_a_ford() {
    let map =
        content::load_maps(&content::find_assets_dir()).into_iter().find(|(stem, _)| stem == "river_crossing").expect("the river map").1;
    let army = |n: usize, id: &str| ArmySetup { name: id.into(), color: [1.0, 0.0, 0.0], units: vec![id.into(); n], no_general: true };
    let mut b = Battle::new(
        BattleSetup {
            map,
            armies: [army(5, "yari_ashigaru"), army(1, "yari_ashigaru")],
            seed: 3,
            weather: Weather::Clear,
            time_of_day: TimeOfDay::Day,
            time_limit_s: 0.0,
            attacker: None,
        },
        DefLibrary::builtin(),
    );
    let ours: Vec<UnitId> = b.units.iter().filter(|u| u.side == 0).map(|u| u.id).collect();
    b.issue(0, Command::StartBattle).unwrap();
    for (i, &unit) in ours.iter().enumerate() {
        let dest = Vec2::new(420.0 + 45.0 * i as f32, 600.0);
        b.issue(0, Command::Move { unit, dest, facing: Some(Vec2::Y), files: Some(30), run: false }).unwrap();
    }
    let left_behind = |b: &Battle| b.soldiers.iter().filter(|s| ours.contains(&s.unit) && s.alive() && s.pos.y < 550.0).count();
    while left_behind(&b) > 0 {
        b.run_ticks(200);
        assert!(b.tick < 20 * 900, "{} men are still on the wrong side", left_behind(&b));
    }
}
