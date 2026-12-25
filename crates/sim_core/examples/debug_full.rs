use sim_core::mapgen::MapDef;
use sim_core::*;
fn main() {
    let units = ["yari_ashigaru", "yari_ashigaru", "yumi_ashigaru", "katana_samurai", "yari_cavalry"];
    let mut m = MapDef::test_field();
    m.forests.clear();
    let a =
        || ArmySetup { name: "A".into(), color: [1.0, 0.0, 0.0], units: units.iter().map(|s| s.to_string()).collect(), no_general: false };
    let setup = BattleSetup {
        map: m,
        armies: [a(), a()],
        seed: 9,
        weather: Weather::Clear,
        time_of_day: TimeOfDay::Day,
        time_limit_s: 1800.0,
        attacker: None,
    };
    let mut b = Battle::new(setup, DefLibrary::builtin());
    b.issue(0, Command::StartBattle).unwrap();
    let t0 = std::time::Instant::now();
    for t in 0..(20 * 1800) {
        if b.phase != Phase::Battle {
            break;
        }
        if t % 100 == 0 {
            for ui in 0..b.units.len() {
                let u = &b.units[ui];
                if !u.is_active() || matches!(u.order, Order::Attack { .. }) {
                    continue;
                }
                let target = b
                    .units
                    .iter()
                    .filter(|v| v.side != u.side && v.is_active() && b.visible[u.side as usize][v.id as usize])
                    .min_by(|x, y| x.centroid.distance(u.centroid).partial_cmp(&y.centroid.distance(u.centroid)).unwrap())
                    .map(|v| v.id);
                if let Some(t) = target {
                    let _ = b.issue(u.side, Command::Attack { unit: u.id, target: t, run: false });
                } else if !u.marching {
                    let _ = b.issue(
                        u.side,
                        Command::Move { unit: u.id, dest: Vec2::new(u.centroid.x, 400.0), facing: None, files: None, run: false },
                    );
                }
            }
        }
        b.step();
        if t % 1200 == 0 || (t > 2400 && t % 20 == 0) {
            println!("--- t={}s", t / 20);
            for u in &b.units {
                if u.side == 1 {
                    println!(
                        "{:>2} s{} {:<22} alive {:>3}/{:<3} mor {:>5.1} {:?} fat {:.2} melee {} eng {} c=({:.0},{:.0}) {:?}",
                        u.id,
                        u.side,
                        u.name,
                        u.alive,
                        u.initial,
                        u.morale,
                        u.morale_state,
                        u.fatigue,
                        u.in_melee,
                        u.engage,
                        u.centroid.x,
                        u.centroid.y,
                        u.order
                    );
                    println!("     {:?}", u.morale_breakdown);
                }
            }
        }
    }
    println!("{:?} in {:?}", b.result.map(|r| (r.winner, r.reason, r.duration_s, r.dead, r.escaped)), t0.elapsed());
}
