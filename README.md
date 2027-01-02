# Sengoku Battle Simulator

A real-time tactical battle simulator set in Sengoku-period Japan, written in Rust.
Field battles and naval battles, without a campaign. You command one army or fleet; an AI commands
the other. Every soldier is simulated individually, and the same battle can be viewed as a
2D tactical map or in 3D (press **Tab**).

## Running

```sh
cargo run --release -p game            # the game (binary: battle-sim)
cargo test --release -p sim_core -p ai # rule, determinism and AI behaviour tests
cargo run --release -p headless -- ai-vs-ai --battles 20   # AI-vs-AI batch
cargo dev -- --quick --3d              # fast dev loop (Bevy linked dynamically)
cargo build --release -p game --no-default-features   # ship build, no dev tools
```

The `game` crate's `devtools` feature (on by default) adds `--input-script`
and `--record-script`; `dynamic` links Bevy as a dylib for faster incremental
builds (dev only; `cargo dev` is an alias for it).

Requires Rust 1.97+ (uses Bevy 0.20).

### Controls

| Input | Action |
|---|---|
| Left-click / left-drag | Select a unit / box-select (Shift adds) |
| Right-click ground | Move (groups keep their layout) |
| Right-drag | Form a battle line: frontage and facing from the drag |
| Right-click enemy | Attack; **double** right-click = run / charge |
| H / R / F / G | Halt / toggle run / fire at will / general's rally |
| T / C | Horses trot / canter; R is their gallop, and the same key again a walk |
| Enter | Start the battle (deployment) |
| Ctrl+1..9, 1..9, Ctrl+A | Set group, select group, select all |
| WASD / arrows, wheel | Pan, zoom |
| Q/E, Z/X, middle-drag | Rotate and tilt (3D) |
| Shift + right-click on a building of your castle | Burn it, so that the enemy cannot use it |
| Ctrl + right-click / right-drag | Queue the order: carried out after those before it (Cmd works too) |
| Hold Space | Show where all your units are headed, with their queued orders |
| B, + / - | Pause (orders still allowed), game speed |
| Tab | Switch 2D ⇄ 3D |
| P | Photo mode (see below) |
| ` (backquote) | AI debug window |
| Esc | Pause menu |

At sea most of it is the same, with ships for units. What differs:

| Input | Action |
|---|---|
| Right-click water | Sail there (several ships keep their places) |
| Right-drag | Form the fleet's present formation there |
| Right-click enemy ship | Attack with missiles; **double** right-click or Alt = ram and board |
| H / R / T | Halt / row hard / sail |
| F / V | Fire at will / fire arrows |
| C | Cut loose from a grappled ship |
| L | Next formation |
| G | The flagship's drum, which steadies the fleet |

A battle that starts in 3D opens with a flight over the field; any key ends it.

**Photo mode** (P) hides the HUD and stops the battle. The camera can go right up to a
soldier or lie on the ground: WASD, Q/E, Z/X and the wheel as usual, R/F to raise and lower
it. Enter saves a picture to `pictures/`, Space lets the battle go on, P or Esc goes back.

## What is simulated

- **Soldiers**: each has a position, facing, HP, a melee opponent, ammunition and
  reload timers. Formations are ranks × files with per-type spacing; units march
  along A* paths and wheel; soldiers steer to their slots with mass-weighted separation.
- **Terrain**: a heightmap plus terrain types (grass, forest, road, fords, deep
  water, rough ground, rice paddies). These affect speed, fatigue, melee defence,
  line of sight and missile range. Slope gives the uphill side a melee advantage.
- **Bridges, palisades and houses**: a bridge carries a road over deep water. Men climb a
  palisade slowly, horses go round it, and it stops half of the low missiles. Nobody enters a
  house, and it blocks sight and missiles. See [ADR 8](docs/adr/0008-works-are-a-layer-of-their-own.md).
- **Castles**: up to four storeys of stone, open to the sky, with ramps and gates between them.
  Men on foot climb every wall, slowly by hand or faster and safer by ladder, and may fall: from
  12 m hardly anybody survives. Cannon and mangonels break walls into rubble that can be walked
  up, gates are rammed, burnt or taken from within, and fire spreads through towers and keeps
  but leaves the stone. The attacker wins by routing the garrison or by holding the highest
  storey for 3 minutes. Right-click a piece of a castle to bombard, burn, ram or climb it, or to
  man it if it is yours. See [ADR 11](docs/adr/0011-castles-are-ground.md).
- **Buildings and fire in castles**: barracks, halls, stables and stores block the way and give
  cover. Fire wounds whoever is close, drives men and horses back, leaps with the wind, hides men
  in smoke and lights them up by night. What burns through or is shot to pieces falls on those
  beside it, and a powder store blows up. See
  [ADR 14](docs/adr/0014-buildings-and-fire-are-part-of-the-battle.md).
- **Melee**: hit chance from attack against defence, with modifiers for flank and
  rear attacks, slope, fatigue, wavering, stun and fighting more than one enemy.
  Armour reduces damage; armour-piercing damage ignores it.
- **Charges**: impact scales with mass × speed and causes knockback and stun.
  Spear units standing still brace and wreck frontal cavalry charges.
- **Missiles**: every arrow and bullet is a real ballistic projectile with
  aim spread, target leading, high-arc fire over friendly troops, terrain
  impacts and friendly fire. Matchlocks misfire in the rain, and their smoke
  gives away hidden units.
- **Morale**: recomputed every half second from about a dozen factors. You can
  see the full breakdown in the unit panel. Units go Steady → Wavering →
  Routing → Rallied or Shattered, and routs spread to nearby units. Warrior monks are
  *fearless* (friends in flight don't shake them) and *inspiring* (friends within 50 m get
  +6 morale); see [ADR 12](docs/adr/0012-traits-are-fields-of-a-unit.md).
- **Pace**: how deadly weapons are and how fast nerves go stands under `rules` in
  `assets/data/units.ron`; replays keep the rules they were fought by
  ([why these](docs/adr/0005-slower-fights-and-weaker-missiles.md)).
- **Fatigue**: running, fighting, climbing, water and rain tire units, which
  slows them and weakens them in combat.
- **Command**: the general's aura steadies nearby units, a Rally ability can
  recover them, and the general's death shakes the whole army.
- **Fog of war**: each side only sees what its units can see. Forests hide units.
  Weather and time of day cut sight range.
- **Attacker and defender**: battles last at most 30 minutes. The attacker must
  destroy 80% of the defender by then, or the defender wins. An army that has
  lost 80%, not counting units that may still rally, retreats early once there
  has been no fighting for a minute
  ([why](docs/adr/0001-time-limit-and-battle-roles.md), and
  [why 30](docs/adr/0006-thirty-minutes.md)). In custom battles the
  attacker may spend 10% more ([why](docs/adr/0005-slower-fights-and-weaker-missiles.md)),
  and 60% more before a castle.

## Battles at sea

**Naval Battle** in the menu: 1 to 20 ships a side, bought from a budget, on three maps, or one of the two
battles of Kizugawaguchi (1576 and 1578). They have rules of their own
([why](docs/adr/0010-battles-at-sea-are-a-game-of-their-own.md)); ships and rules stand in
`assets/naval/ships.ron`.

- **Ships**: *kobaya* (quick boats), *sekibune* (the workhorse), *atakebune* (a floating castle)
  and the iron-clad *tekkōsen*. Each has a hull, a crew, tired or fresh rowers and a spirit, and takes
  orders by herself.
- **Sailing**: big ships gather speed and turn slowly. Wind helps or hinders sails, currents carry
  everyone, and shoals stop ships that draw too much water.
- **Shooting**: archers, matchlocks and, on the tekkōsen, heavy guns, each man for himself from where he stands
  on deck. Shields along the side cover him. Swell spoils aim, and rain the matchlocks.
- **Fire**: fire arrows and *hōroku* (clay bombs thrown from close by) set ships alight. Fire spreads,
  the crew fights it, rain helps them, and iron hardly burns.
- **Boarding**: ships that touch are tied together, and men climb across and fight on the decks. A ship
  whose crew is gone is taken. High sides are hard to climb.
- **Spirit**: losses, fire, boarders and the loss of the flagship break a crew, and she flees.

The admiral of the other fleet has the same three difficulties as the general on land, and keeps to the fog of war.

## AI

The AI works in three layers, all issuing the same `Command`s a player uses:
1. **General**: scores every possible plan and follows the best one, changing it
   as the battle develops:
   *Advance in line*, *Hold the high ground*, *Missile defence* (stand and
   shoot when it clearly out-shoots the enemy; arrows fire over the line from
   behind it) and *Refuse a flank* (echelon back the wing facing superior
   enemy cavalry). A defender instead *holds its position*, on high ground if
   there is any nearby, and doesn't let itself be lured away. An attacker
   gathers out of range, rests, and goes in as one line; in the last 8 minutes
   it stops waiting. Several units can also act together in stages: *hammer and
   anvil* (Normal and Hard), and on Hard *feigned retreat*, *refuse and
   counterattack* and *breakthrough*.
2. **Groups**: keeps the line together, places missile units and pulls them
   back, sends cavalry around the flanks and cycles their charges, keeps horse
   archers skirmishing, and holds a reserve. On Hard the reserve swings round
   to hit the flank of enemies locked in melee with the line.
3. **Unit reflexes**: avoids braced spears, rests exhausted infantry instead
   of chasing routers into arrow fire, doesn't chase cavalry with foot
   soldiers, keeps formations out of woods, keeps retreats on the map, and
   rallies with the general. On Normal and Hard horses choose their gait by
   distance, urgency, strength and the enemies in sight: a walk or a trot to wait,
   a canter round the flank, a gallop to charge, chase or get away.

On Hard, a tactical layer uses forecasts of who will break and when: archers stop
as soon as they are in range and share out their targets, the line stays out of
range until they have done their work, units that have fled gather and go back
together, horsemen ride down the fleeing, and a charge is shared out so that it
breaks as much of the enemy as possible. A defender also asks a small learned judge
whether to charge, shoot it out or pull back a little.

The AI respects fog of war. Difficulty changes reaction time and decision
quality (matchups, focus fire, fatigue discipline, plans), not unit stats. As
defenders, Easy always and Normal about half the time lose patience and march out
to you. Hard is clearly stronger than Normal.

Every general has a **personality**: Aggressive, Defensive, Cunning, Cautious or
Opportunistic. Choose it in the menu or with `--general NAME`; by default it is
random. The historical battles have their own. It changes habits, not strength.
The AI debug window (backquote) shows the plan scores, the manoeuvre and the
influence map.

How each difficulty compares, and how to measure changes, is in
`docs/AI_RESULTS.md`. A plan for training the AI with reinforcement learning
is in `docs/RL_PLAN.md`. Design decisions are recorded in `docs/adr`.

## Project layout

```
crates/sim_core   pure-Rust deterministic simulation (no engine dependency)
crates/ai         enemy commander + army composition
crates/ai_baseline frozen copy of the AI, kept as a fixed benchmark opponent
crates/ai_baseline_v2 the same from before plans were scored
crates/ai_baseline_v3 the same from before Hard's tactical layer
crates/ai_baseline_v4 the same with it; the current benchmark
crates/sim_base   what the rules on land and at sea share: tick, vectors, noise, weather
crates/naval_core pure-Rust deterministic simulation of battles at sea (knows nothing of sim_core)
crates/naval_ai   enemy admiral + fleet composition
crates/headless   AI-vs-AI batches, benchmark, replay verification, traces
crates/game_core     Bevy resources for the battle, input, camera state, CLI args (no AI dependency)
crates/game_session  starts battles and replays, steps the sim, lets the AI or a recording give orders
crates/game_audio    everything heard: mixer and reverb, combat, crowds, marching, ambience, music (depends on game_core only)
crates/game_render   2D and 3D renderers (depends on game_core only)
crates/game_ui       egui menus, HUD (one module per panel), tutorial
crates/naval_session  starts naval battles and replays, steps them, takes the player's orders
crates/naval_render  sea, coast, ships, crews and the 2D chart (on game_render's stage; no AI dependency)
crates/naval_audio   what a battle at sea sounds like, played through game_audio
crates/naval_ui      the naval page of the menu, HUD, lessons, results
crates/game_devtools input scripts and recording (optional, feature `devtools`)
crates/game          the `battle-sim` binary: wires the plugins, CLI quick-start
wiki              the wiki: a React site about the game's rules and the AI's results
assets/audio      sounds, music and voices (tools/audio builds most of them)
assets/fonts      the typeface of the titles
assets/data       units.ron (hot-reloaded while the game runs)
assets/naval      ships, their decks, sea maps and historical naval battles
assets/maps       procedural map descriptions (hills, ridges, rivers, forests...)
assets/models     soldiers, horses, plants, buildings and ships at four levels of detail, written by tools/blender
assets/textures   ground (tools/textures), soldiers, their animation and foliage (tools/blender)
assets/scenarios  tutorial and historical-inspired battles
```

## Wiki

`wiki/` explains the units, combat, terrain, fatigue and morale, and shows how the AI
does in dashboards. It is a single-page app (Vite, React 19, MUI).

```sh
export VOLTA_FEATURE_PNPM=1   # lets Volta manage pnpm; put it in your shell profile
cd wiki
pnpm install
pnpm dev      # http://localhost:5173
pnpm test     # also checks that the wiki's formulas still match the Rust source
pnpm build    # to wiki/dist; the web server must answer unknown paths with index.html
```

- [Volta](https://volta.sh) picks the versions of Node and pnpm from `wiki/package.json`.
- Unit stats, combat rules and measurements are read from `assets/` and `docs/ai_data`
  when the wiki is built, so changes there show up by themselves.
- The units' pictures and the textures of their 3D view, in `assets/wiki`, are made by Blender. After
  changing the soldiers, make them again with `--wiki`: see `tools/blender/README.md`. The 3D view
  (three.js) takes the models and their animation straight from the game's files.
- The rules in Rust are written a second time in `wiki/src/game/mechanics.ts`. After changing
  morale, fatigue, terrain or combat, `pnpm test` says what no longer agrees.

## Tools

```sh
cargo run --release -p headless -- ai-vs-ai --battles 20 [--map river_crossing] [--a hard --b easy] [--mirror]
cargo run --release -p headless -- siege --battles 16 --a hard --b hard [--map castle_fushimi] [--trace]   # AIs storm and hold the castles
cargo run --release -p headless -- duel --a hard/cunning --b v4:hard [--seeds 40] [--asym] [--list] [--held-out] [--params FILE]
cargo run --release -p headless -- exam --a hard --b v4:hard [--held-out] [--new]   # small situations with a known answer (half a minute)
cargo run --release -p headless -- evaluate --a hard --b v4:hard  # new seeds, maps, army mixes, opponents and situations, one at a time (10 minutes)
cargo run --release -p headless -- balance --try "; melee_lethality=0.3; original"   # what battles are like by other combat rules
cargo run --release -p headless -- matchup                        # can an army without archers beat one full of them?
cargo run --release -p headless -- lab                            # what the simulation rewards: flanks, volleys, width, fatigue...
cargo run --release -p headless -- anatomy --a hard --b v4:hard   # what breaks units, how long fights last, who arrives together
cargo run --release -p headless -- regret --role defender         # what other orders would have been worth
cargo run --release -p headless -- fights --seed 1000001          # check the AI's forecasts on fights it wasn't fitted to
cargo run --release -p headless -- forks --for 60 --horizon 240 --csv forks.csv   # copied battles to learn from (an hour)
cargo run --release -p headless -- learn --data forks.csv         # teach the judge, and check what it gains
cargo run --release -p headless -- tune --out target/tune         # tune the AI's numbers with CMA-ES (hours; can be resumed)
cargo run --release -p headless -- scenarios --battles 20         # who wins the historical battles
cargo run --release -p headless -- duel-trace --a hard --b easy --seed 3 [--swap] [--every 60]
cargo run --release -p headless -- bench            # ~6,000 soldiers, ms per tick
cargo run --release -p headless -- replay-check     # record a battle, replay it, compare state hashes
cargo run --release -p headless -- trace --map open_plains --every 60
cargo run --release -p headless -- naval --battles 40 --a hard --b normal [--map island_strait] [--budget 4000] [--mirror]   # fleets of the AI against each other
cargo run --release -p headless -- naval --scenarios --battles 20   # who wins the historical battles at sea
cargo run --release -p headless -- naval --check --battles 6        # record naval battles, replay them, compare state hashes
cargo run --release -p game -- --quick --3d --spectate --follow   # watch AI vs AI
cargo run --release -p game -- --naval --map island_strait --3d --spectate   # the same at sea
cargo run --release -p game -- --naval-scenario 2_kizugawaguchi_1578 --3d    # a historical naval battle
# Repeatable 3D screenshot and frame time; renders offscreen, so it works with the screen locked:
cargo run --release -p game -- --quick --3d --spectate --mute --focus 400,150 --dist 110 --pitch 0.4 \
  --offscreen 3200x1800 --after 8 --fps --screenshot shot.png
# Worst case for the renderer: two large armies fighting from the first seconds:
cargo run --release -p game -- --quick --melee --budget 30000 --3d --spectate --mute --follow --dist 60 \
  --offscreen 3200x1800 --after 14 --fps --screenshot melee.png
# Armies of only some kinds of unit, here cavalry that walks into the fight:
cargo run --release -p game -- --quick --melee --walk --army yari_cavalry,bow_cavalry --3d --spectate --unit cavalry --dist 9
# Whether 8,000 soldiers still draw within 16.6 ms a frame at 3200x1800, the window on a Retina screen (meant for
# an M1 Pro; a few minutes for seventeen viewpoints on land and six at sea). PERF_SIZE=1920x1080 for another size:
tools/perf.sh
# Pictures from fixed places, to compare two builds: on land and at sea.
tools/views.sh target/views
tools/naval_views.sh target/naval-views
# What each part of the 3D view costs (`profile`, or `sea` with --naval), and each level of detail of the soldiers (`lods`); a minute each.
# Run one at a time with nothing else going on:
cargo run --release -p game -- --quick --melee --budget 30000 --3d --spectate --mute --seed 7 --focus 640,500 \
  --dist 110 --pitch 0.4 --offscreen 1920x1080 --render-bench lods
```

### Graphics

As shipped, the 3D view is made to draw 8,000 soldiers at 60 frames a second on
an M1 Pro: a frame takes 14 to 16.6 ms at 3200x1800, the size of the window on a
Retina screen. The main menu and the pause menu offer four presets:

| Preset | 3D view | Models, grass and shadows | Bloom | Ambient occlusion | A frame at 3200x1800 |
|---|---|---|---|---|---|
| Low | 1.5 million pixels | near | no | no | 8 ms |
| **Medium** (default) | 3.25 million pixels | usual | yes | yes | 16 ms |
| High | every pixel | further | yes | yes | 24 ms |
| Ultra | every pixel | furthest | yes | yes | 36 ms |

Each part can also be set by itself. A 3D view with every pixel also keeps finer
models further out and has thicker grass, because there it shows. High detail, as in
Ultra, also has denser tufts of grass that reach 260 m instead of 150 m, and more
trees on the hills around. With fewer pixels than the window, the
picture is enlarged with a sharpening filter; the interface, photos and small
windows are always drawn in full. `--graphics` takes a preset or words such as
`fast+high-detail+bloom` (`fast`, `balanced`, `full`; `low-detail`,
`medium-detail`, `high-detail`; `bloom`, `occlusion`, `none`). The choice is
kept in `saves/graphics.txt`. `tools/perf.sh presets` and `tools/perf.sh
effects` measure them.

At sea, High and Ultra also mirror ships, their fires and the land in the water. Medium does
so only in clear weather by day and at dusk: at other times a frame would take too long. 40 ships with 1,760 fighting men take about 13 ms a frame at the same size on Medium.

Every map has a **season**; a quick battle can choose another one in the menu, or
with `--season spring|summer|autumn|winter`. It changes trees, ground, fields and
what falls from the sky (rain is snow in winter), but no rules.

Hamlets, camps, and the castle or temple in the distance stand only outside the
battlefield. On it, garden fences, wells, carts and vegetables around the houses
of a village are for the eye alone: men walk through them, and fences break.
So are trampled ground, blood, lost weapons, arrows in the stakes of a palisade
and the damage to it, folds and gullies in the land, and smoke, which hides
nobody. The simulation doesn't know about any of them.

### Sound

```sh
# Write what the game would play to a file; with an input script the recording is repeatable:
cargo run --release -p game -- --audio-capture mix.wav --input-script assets/scripts/river_rain_dusk.ron
RUST_LOG=game_audio=debug cargo run --release -p game   # print every sound with its volume and side
cargo run --release -p game_audio --example mix_bench   # what mixing the whole budget of voices costs
# How loud every sound is; --write sets the levels in the catalogue
# (these need Python with tools/audio/requirements.txt):
python tools/audio/levels.py
# Rebuild the sounds and the music, the first time after fetching 800 MB of recordings:
python tools/audio/fetch_sources.py
python tools/audio/build_sea.py && python tools/audio/build_ambience.py && python tools/audio/build_battle.py && python tools/audio/build_music.py
```

### Scripted input (automated play-testing)

```sh
cargo run --release -p game -- --mute --input-script assets/scripts/smoke.ron
cargo run --release -p game -- --mute --input-script assets/scripts/menu_flow.ron
cargo run --release -p game -- --mute --input-script assets/scripts/fight.ron
.claude/skills/verify/playtest.sh       # all of them, a few at a time
.claude/skills/verify/compare-playtests.sh BEFORE AFTER   # whether two such runs ended in the same states
```

A script (RON; every step and check is listed in `crates/game_devtools/src/script.rs`)
moves a virtual mouse, clicks, drags, presses keys and clicks UI widgets by
label, then checks the result:

```ron
(
    name: "example",
    launch: ["--quick", "--map", "open_plains", "--seed", "3"],  // optional: start a battle
    window: Some((1600, 900)),
    steps: [
        ClickUi("Start Battle"),
        Require(Phase(Deployment)),            // a failure here ends the script
        Click(Left, At(OwnNamed("Yari Ashigaru I"))),
        Drag(Right, World(330, 170), World(470, 170), 0.3),
        Chord(["Ctrl", "1"]),
        Expect(Order(Own(0), Move)),
        WaitUntil(Exists(SeenEnemy), 60),
        Expect(Any([Morale(Own(0), Steady), AliveBetween(Own(0), 100, 120)])),
        Screenshot("shot.png"),
    ],
)
```

- `{}` in the name of a `Screenshot` becomes the number of the picture, so that
  `Repeat(24, [Screenshot("{}.png"), Wait(0.2)])` shows a movement. With
  `--offscreen` nothing can cover the picture.
- The script is checked before it starts: misspelled fields, launch flags, map
  names, keys and unit types are reported as `file:line`, and the game exits
  with code 2. `cargo test -p game_devtools` checks the shipped scripts too.
- `Repeat(3, [...])` does steps several times. `Include("setup.ron")` does the
  steps of another file, `(steps: [...])`, found relative to the including one.
- `SetSpeed(20)` sets any game speed up to 48; `RunTicks(500)` simulates exactly
  that many ticks (20 per game second) as fast as possible. Neither is player
  input, so a `--record-script` recording doesn't contain them.
- At sea, places and checks name ships: `Click(Right, Ship(SeenEnemy))`, `Expect(Ship(Own(0), Sail(true)))`.
  See `crates/game_devtools/src/naval.rs`.
- Failures name the script line and the latest `Log` heading.
- Steps are sent as real window events before Bevy's input systems run, so
  the game and the egui UI handle them like a player's input.
- While a script runs it owns the input (real mouse/keyboard events are
  dropped) and the game advances a fixed 1/60 s per frame, so a run is
  repeatable: the same script ends in the same sim state every time.
- `ClickUi("label")` waits until the widget is drawn, enabled and still.
  Repeated labels get unique names (`"+ Yari Samurai"`, `"Play Tutorial"`);
  `DumpUi` lists every label on screen, `DumpUnits` every unit.
- Output goes to `target/script-runs/<script>/` (`--script-out` to change):
  `report.txt`, screenshots, and for each failed check a screenshot plus the
  UI, battle state and every unit. The game exits with code 1 if a check failed.

`smoke.ron` covers battlefield controls in 2D and 3D (57 checks);
`graphics.ron` changes the graphics settings during a battle (22 checks);
`menu_flow.ron` clicks through menu, custom battle, HUD, pause menu, retreat,
results and replay (49 checks; it saves a replay into `replays/`);
`tutorial.ron` plays the tutorial by its checklist and wins;
`rout_and_rally.ron` has a unit break, flee, regroup and be rallied;
`time_limit.ron` lets the clock run out;
`siege_attack.ron` and `siege_defence.ron` give orders to those who storm and who hold a castle;
`castle_fire.ron` burns the buildings of a castle;
`naval.ron` covers the naval page of the menu and all controls at sea, and `kizugawaguchi.ron` has two AI
fleets fight a historical battle.
The others let two AI armies fight to a result: `fight.ron`, the four historical
scenarios, and three more maps in rain, in fog and by night. The steps they share are
in `assets/scripts/parts/`.

### Recording a session

```sh
cargo run --release -p game -- --quick --record-script my_bug.ron
cargo run --release -p game -- --input-script my_bug.ron     # replays it exactly
```

Records your real mouse and keyboard input frame by frame (the game runs at a
fixed 60 fps while recording). The file ends with checks on the final screen,
sim tick and state hash, so replaying it confirms it reaches the same state.
Add `Expect(...)` steps to turn it into a regression test. Recordings replay
in real time (60 fps).

An exact recording breaks as soon as the layout or the balance changes. For a
test that should last, add `--sturdy`:

```sh
cargo run --release -p game -- --quick --record-script my_test.ron --sturdy
```

This writes readable steps instead, such as `ClickUi("Start Battle")`,
`Click(Left, At(OwnNamed("Yari Ashigaru I")))` and `Click(Right, World(466.0, 160.0))`.
Pauses are kept, but timing is only close to the original, so the file ends
with a check on the screen, not on the sim state. Add your own `Expect(...)`
steps, and replace long `Wait`s with `WaitUntil(...)`.

Replays are saved from the results screen to `replays/`. Each one contains the
setup, the unit file and the full command log, and plays back exactly.

## License

MIT. See [LICENSE](LICENSE).
