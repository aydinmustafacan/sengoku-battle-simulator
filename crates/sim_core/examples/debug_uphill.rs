use sim_core::mapgen::{Hill, MapDef};
use sim_core::*;
fn main() {
    let mut map = MapDef::test_field();
    map.hills.clear();
    map.forests.clear();
    map.noise_amp = 0.0;
    map.hills.push(Hill { x: 400.0, y: 450.0, radius: 140.0, height: 25.0 });
    let a = |u: &str| ArmySetup { name: "x".into(), color: [0.0; 3], units: vec![u.into()], no_general: true };
    let setup = BattleSetup {
        map,
        armies: [a("yari_samurai"), a("yari_samurai")],
        seed: 1,
        weather: Weather::Clear,
        time_of_day: TimeOfDay::Day,
        time_limit_s: 600.0,
        attacker: None,
    };
    let mut b = Battle::new(setup, DefLibrary::builtin());
    b.issue(0, Command::StartBattle).unwrap();
    b.teleport_unit(0, Vec2::new(400.0, 300.0), Vec2::Y);
    b.teleport_unit(1, Vec2::new(400.0, 440.0), -Vec2::Y);
    b.issue(0, Command::Attack { unit: 0, target: 1, run: false }).unwrap();
    for t in 0..(20 * 240) {
        b.step();
        if t % 200 == 0 {
            for u in &b.units {
                println!(
                    "t={:>4} {} alive {} morale {:.1} {:?} fat {:.2} melee {} engage {} c=({:.0},{:.0}) h={:.1} order {:?}",
                    t / 20,
                    u.id,
                    u.alive,
                    u.morale,
                    u.morale_state,
                    u.fatigue,
                    u.in_melee,
                    u.engage,
                    u.centroid.x,
                    u.centroid.y,
                    b.terrain.height_at(u.centroid),
                    u.order
                );
            }
        }
    }
}
