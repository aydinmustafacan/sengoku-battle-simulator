# Sengoku Battle Simulator — Development Plan

A real-time tactical battle simulator set in feudal Japan (Sengoku period), in the
spirit of Total War-style field battles. **Battles only — no campaign layer.**
The player commands one army; an AI commands the other. The goal is the most
realistic simulation we can get. We build it in **2D first, then 3D**, in Rust.

> Scope note: the game is inspired by the *genre*. All unit names, art, UI,
> maps and audio are our own (historical Sengoku-era unit types are fair game;
> another game's assets, names and look are not).

---

## 1. Goals and non-goals

**Goals**
- Soldier-level simulation: each soldier is an individual agent inside a unit
  (target: 3,000–6,000 soldiers on the field at a stable 60 FPS render, ~20 Hz sim tick).
- Realism-driven systems: formations, morale and rout, fatigue, terrain
  (height, slope, forest, water), line of sight, missile ballistics, charges,
  flanking, command radius of the general.
- A competent AI opponent that plays with a plan, not just "attack nearest".
- Deterministic, headless-testable simulation core (replays, AI-vs-AI balance runs).
- 2D top-down version that is fully playable, then a 3D presentation on the same core.

**Non-goals (for now)**
- Campaign map, diplomacy, economy, army recruitment between battles.
- Multiplayer (we keep the sim deterministic so it stays possible later).
- Sieges (a possible late extension). Naval battles were on this list too, but exist now: see
  [ADR 10](docs/adr/0010-battles-at-sea-are-a-game-of-their-own.md).

---

## 2. The key architectural decision

**The simulation never knows whether it is being drawn in 2D or 3D.**

The world is modelled as a 2D plane plus a heightmap (2.5D) from day one.
Height already affects slope, speed, fatigue, line of sight, missile range and
combat bonuses in the 2D version — the 2D renderer just shows it as shading /
contour lines. Switching to 3D then means writing a new *presentation layer*,
not rewriting game logic.

```
┌────────────────────────────────────────────────────────────┐
│ app (Bevy)          window, input, camera, UI, audio        │
│   ├── render_2d     sprites/shapes, top-down, heightmap tint│
│   └── render_3d     terrain mesh, instanced soldiers, anims │
├────────────────────────────────────────────────────────────┤
│ sim_bridge          Bevy plugin: ticks the sim on a fixed    │
│                     timestep, turns input into Commands,     │
│                     exposes interpolated snapshots to render │
├────────────────────────────────────────────────────────────┤
│ ai                  enemy commander (produces Commands)      │
├────────────────────────────────────────────────────────────┤
│ sim_core            pure Rust, no Bevy, no rendering         │
│                     world, units, soldiers, combat, morale   │
└────────────────────────────────────────────────────────────┘
```

- **Player and AI talk to the sim through the same `Command` API**
  (`Move`, `Attack`, `Halt`, `SetFormation`, `ToggleFireAtWill`, `Charge`, `Withdraw`…).
  The AI has no cheats beyond what we choose to allow — it reads a
  `SideView` filtered by its own line of sight.
- **Fixed timestep** sim (e.g. 20 Hz, 50 ms ticks); the renderer interpolates
  between the last two snapshots. Speed controls (pause, 0.5×, 1×, 2×, 4×)
  just change how many ticks run per frame.
- **Determinism**: seeded RNG (`rand_chacha`) owned by the sim, stable
  iteration order, no wall-clock reads in the core. A battle = initial state +
  seed + command log → exact replay.

---

## 3. Tech stack

| Concern | Choice | Why |
|---|---|---|
| Engine | **Bevy** (latest stable at start) | Most mature Rust engine; good 2D and 3D; ECS fits units/soldiers; strong community |
| UI / debug panels | `bevy_egui` | Fast iteration on HUD, unit cards, tuning sliders |
| Math | `glam` (via Bevy) | Standard |
| RNG | `rand` + `rand_chacha` | Seedable, portable, deterministic |
| Data files | `serde` + `ron` | Unit stats, factions, maps as hot-reloadable data |
| Parallelism | `rayon` in `sim_core` (later) | Parallel per-soldier steps once profiling says so |
| Profiling | `tracing` + Tracy (`bevy/trace_tracy`) | Find where the soldiers' time goes |
| Testing | `cargo test`, `proptest`, `criterion` | Rules tests, invariants, perf benchmarks |

`sim_core` uses plain Rust data structures (struct-of-arrays for soldiers),
not Bevy ECS, so it compiles and tests in seconds without Bevy and stays
under our control for determinism. Pathfinding, spatial hashing and
flow fields are written in-house (they are core to the game and simple
enough to own).

---

## 4. Workspace layout

```
battle-sim/
├── Cargo.toml                 # workspace
├── crates/
│   ├── sim_core/              # no Bevy dependency
│   │   ├── world/             # terrain grid, heightmap, terrain types, LOS
│   │   ├── army/              # Side, Unit, Soldier storage (SoA), General
│   │   ├── orders/            # Command enum, order queue, validation
│   │   ├── movement/          # formations, flow fields, steering, collisions
│   │   ├── combat/            # melee, missiles, charges, damage model
│   │   ├── morale/            # morale, fatigue, rout, rally
│   │   ├── spatial/           # uniform-grid spatial hash
│   │   └── battle.rs          # Battle::step(), victory conditions, snapshots
│   ├── ai/                    # enemy commander (depends on sim_core only)
│   ├── sim_bridge/            # Bevy plugin wrapping sim_core
│   ├── render_2d/
│   ├── render_3d/             # phase 6+
│   ├── app/                   # binary: menus, battle setup, HUD
│   └── headless/              # binary: AI-vs-AI batch runs, replays, benchmarks
└── assets/
    ├── data/units/*.ron       # unit definitions
    ├── data/factions/*.ron
    └── maps/*.ron + heightmaps
```

---

## 5. Simulation model (where the realism lives)

### 5.1 Units and soldiers
- **Unit**: a group of 40–160 soldiers with a type, formation, orders, morale,
  fatigue, ammo, experience. Units are what the player commands.
- **Soldier**: position, facing, velocity, hit points, assigned formation slot,
  current combat target, state (idle / moving / fighting / reloading / fleeing / dead).
- Initial unit roster (historical Sengoku types, own stats):
  - Yari ashigaru (spear levy) — cheap, braced vs cavalry
  - Yumi ashigaru (bow levy) — arcing fire, can fire over friendlies
  - Teppō ashigaru (matchlock) — direct fire, slow reload, scares cavalry, weather-sensitive
  - Yari samurai, Katana samurai, Naginata samurai — elite melee roles
  - Yumi samurai — elite archers
  - Yari cavalry, Bow cavalry — shock and skirmish
  - General's bodyguard (hatamoto) — morale anchor
- Stats per type (data file): melee attack, defence, armour, charge bonus,
  bonus vs cavalry, mass, speed (walk/run), stamina, morale, missile range,
  accuracy, reload time, ammo.

### 5.2 Formations and movement
- Formation = ranks × files with spacing; slots computed relative to the unit's
  anchor and facing. Player drags to set line width and facing (like a
  drag-to-deploy line).
- Unit-level path: **flow field** / A* on the terrain grid (cost = slope,
  forest, water, obstacles). Soldiers steer to their slot with separation and
  local avoidance; units keep cohesion while marching and wheel when turning.
- Terrain effects: uphill slows and tires, forests break formation and block
  cavalry charges, shallow rivers slow and penalise defence, roads speed up.

### 5.3 Combat
- **Melee**: soldiers pair up with nearby enemies; each exchange rolls attack
  vs defence → hit → damage vs armour. Modifiers: flank/rear attack, uphill,
  fatigue, braced spears vs cavalry, formation disruption.
- **Charges**: mass × speed on impact → knockback and bonus damage for a short
  window; charging into braced spears is punished; charges into the rear are devastating.
- **Missiles**: individual projectiles with simple ballistic arcs (arrows) or
  near-direct fire (matchlocks). Accuracy falls with range; height adds range;
  shields/armour/cover reduce hits; friendly-fire possible for direct fire.
  Fire-at-will vs hold-fire toggle.
- **Line of sight**: heightmap raycasts + forest blocks. Units hidden in
  forests until spotted. Drives both missile targeting and fog of war.

### 5.4 Morale, fatigue and rout (the heart of the realism)
- Morale per unit from: casualties (recent and total), flanked/surrounded,
  general nearby (aura) or dead, nearby friendlies routing, enemy cavalry
  nearby, being under missile fire, fatigue, winning the fight in front.
- States: Steady → Wavering → Routing → (Rallied | Shattered).
  Routing units flee to the map edge; may rally if pressure drops and the
  general is near. Chain routs emerge naturally.
- Fatigue: running, fighting, climbing raise it; resting lowers it. Fatigue
  reduces speed, attack and morale.
- Battle ends when a side routs/shatters entirely, the general and most of the
  army are lost, or a time limit expires.

### 5.5 Weather and time of day (later phase)
- Rain: matchlocks misfire, reduced visibility, more fatigue.
- Fog / night: shorter sight ranges.

---

## 6. AI design

Three layers, each a separate module in `crates/ai`, all issuing normal `Command`s:

1. **General (strategic, every ~2 s)**: read the field via its own LOS, compare
   army strengths, pick a battle plan — *Hold high ground*, *Advance in line*,
   *Refuse a flank*, *Cavalry envelopment*, *Skirmish and withdraw*.
   Uses influence maps (threat, control, height value).
2. **Group commander (tactical, every ~0.5 s)**: splits army into groups
   (centre, left, right, reserve, missiles, cavalry); keeps lines together,
   assigns targets, commits reserves, protects flanks and missile units.
3. **Unit behaviour (every tick)**: utility scoring for the unit's local
   decisions — engage, fire, reposition, brace, pull back when exhausted,
   chase routers (cavalry), avoid spearmen (cavalry).

Difficulty = reaction time, how well it reads the battle, whether it sees
through fog of war — **not** stat bonuses by default.

Tuning harness: `headless` runs thousands of AI-vs-AI battles with different
seeds and reports win rates per unit type / plan, so balance and AI quality are
measured, not guessed.

---

## 7. Phases and milestones

Each phase ends with something playable or measurable. Rough sizes assume one
developer working part-time; they are guesses to be corrected as we go.

### Phase 0 — Foundations (≈1 week)
- Cargo workspace, crates as above, CI (fmt, clippy, tests).
- Bevy window with a 2D camera (pan, zoom), egui debug panel.
- `sim_core` skeleton: `Battle`, fixed-timestep `step()`, seeded RNG, snapshot type.
- **Exit:** empty battlefield renders; sim ticks headlessly in a test.

### Phase 1 — Terrain, units and movement in 2D (≈2–3 weeks)
- Grid terrain + heightmap + terrain types loaded from a map file; 2D render
  with height tint and contour lines.
- Units with soldiers in formations; select (click, box-select), move,
  drag-to-set line width/facing, run vs walk, halt.
- Flow-field pathfinding, slot steering, soldier separation, spatial hash.
- **Exit:** move 20 units × 100 soldiers around a hilly map smoothly, with
  formations holding and wheeling.

### Phase 2 — Combat (≈3–4 weeks)
- Melee engagement, damage model, death; charges with mass and bracing.
- Missile units with projectiles, ammo, reload, fire-at-will.
- Line-of-sight raycasts on the heightmap; flank/rear detection.
- Unit stats from `.ron` data files with hot reload.
- **Exit:** scripted test scenarios produce sensible results
  (spears beat cavalry head-on, cavalry wins in the rear, missiles thin an
  approaching unit, uphill defender has the edge).

### Phase 3 — Morale, fatigue, rout, victory (≈2 weeks)
- Morale model, fatigue, routing/rallying, general's aura, chain routs.
- Victory/defeat conditions, end-of-battle stats screen.
- **Exit:** battles end through rout cascades rather than everyone dying.

### Phase 4 — AI opponent v1 (≈3–4 weeks)
- Unit-behaviour layer, then group commander, then general with 2–3 plans.
- Fog of war for the AI's view and for the player.
- `headless` AI-vs-AI runner with win-rate reports.
- **Exit:** AI beats a passive player, holds a line, flanks with cavalry,
  protects its archers; AI-vs-AI runs complete without stalemates.

### Phase 5 — Complete 2D game (≈2–3 weeks)
- Pre-battle deployment zone and army selection (point budget).
- HUD: unit cards with health/morale/fatigue/ammo, minimap, speed controls, pause-and-order.
- Replays from command logs; save/load battle setups.
- Several maps; balancing pass with the headless harness.
- Performance pass: profile, parallelise soldier steps with `rayon`,
  target 5,000+ soldiers.
- **Exit:** a full battle from setup to result is fun to play in 2D.

### Phase 6 — 3D presentation (≈4–6 weeks)
- `render_3d` crate: terrain mesh from the heightmap, textures by terrain
  type, trees, water, sky/lighting, shadows.
- RTS camera (pan, rotate, zoom, tilt; follow unit).
- Soldiers as **GPU-instanced** meshes with LODs (full mesh near, low-poly
  mid, impostor/billboard far). Simple skeletal or vertex animations:
  idle, walk, run, attack, die, fire/reload.
- Banners (nobori) above units, unit selection markers projected on terrain.
- Picking in 3D (ray vs terrain for orders).
- 2D view kept as a tactical-map toggle — same sim, two renderers.
- **Exit:** the same battle runs in 3D at 60 FPS with thousands of soldiers.

### Phase 7 — Realism and polish (ongoing)
- Weather and time of day; projectile visuals, smoke from matchlocks, dust.
- Audio: positional combat sounds, shouts, war drums/horns (horagai).
- More unit types (siege-free extras), more battle plans for the AI,
  difficulty levels, tutorial scenario, historical battle scenarios with our
  own map recreations of real terrain.

---

## 8. Testing strategy

- **Unit tests** in `sim_core` for each rule (damage, morale, LOS, formations).
- **Scenario tests**: tiny scripted battles with a fixed seed asserting outcome
  ranges (e.g. "spear unit vs cavalry frontal charge: spears win ≥ 80% of 100 seeds").
- **Determinism test**: run a battle twice from the same seed + command log,
  compare state hashes every tick.
- **Benchmarks** (`criterion`) for `Battle::step` at 1k / 5k / 10k soldiers.
- **AI regression**: headless AI-vs-AI suite in CI on a small seed set.

---

## 9. Main risks and how we handle them

| Risk | Mitigation |
|---|---|
| Soldier-level sim too slow | SoA layout, spatial hash, staggered updates for far/idle soldiers, `rayon`, benchmark from Phase 1 |
| Formations look chaotic | Treat formation steering as a first-class feature in Phase 1, tune before combat exists |
| AI feels dumb | Layered AI + headless measurement; design plans around how real armies fought |
| 3D rewrite leaks into logic | Strict crate boundary: `sim_core` has no Bevy dependency, enforced by Cargo |
| Bevy API churn between versions | Pin the Bevy version per phase; upgrade only between phases |
| 3D art/animation workload | Start with simple low-poly stylised models; instancing + few animations; art can improve later |
| Scope creep | Campaign, sieges, multiplayer stay explicitly out until Phase 7 is done |

---

## 10. Open decisions (defaults chosen, can change)

1. **Army scale** — default: up to ~20 units per side, 60–160 soldiers each.
2. **Pause-and-order** — default: yes (active pause), it suits realism-first play.
3. **AI fog of war** — default: AI respects LOS at normal difficulty.
4. **Art direction for 3D** — default: stylised low-poly, readable at distance.
5. **First playable faction set** — default: two generic clans with the same
   roster and different colours; asymmetric rosters later.

---

## 11. Immediate next steps

1. Create the Cargo workspace and the crates listed in §4.
2. Phase 0: Bevy window + camera + egui + headless `Battle::step()` test.
3. Write the first map file (a small hilly field with a forest and a stream)
   and the first three unit definitions (yari ashigaru, yumi ashigaru, yari cavalry).

---

## 12. Implementation status (2026-11-30)

All phases 0–7 have a first implementation. See README.md for how to run.

| Phase | Status | Notes / deviations |
|---|---|---|
| 0 Foundations | Done | Workspace: `sim_core`, `ai`, `headless`, `game`. Bevy **0.16** (latest 0.20 needs Rust 1.97; local toolchain is 1.92). The bridge, 2D and 3D renderers are modules of `game` rather than separate crates; `sim_core` has no Bevy dependency. |
| 1 Terrain & movement | Done | Procedural maps from RON (hills, ridges, rivers with fords, forests, paddies, roads). A* with string-pulling (no flow fields). Soldiers stored as an array of structs. |
| 2 Combat | Done | Melee, charges with bracing and knockback, ballistic arrows and bullets, LOS, flanking. Rule tests in `crates/sim_core/tests/scenarios.rs`. |
| 3 Morale & victory | Done | Per-factor morale breakdown, rout/rally/shatter, general aura + Rally, fatigue, victory conditions. |
| 4 AI | Done | Three layers, fog of war, difficulty levels. Measured: Normal vs Normal 13/14 decisive; Hard beats Easy ~65% with mirrored armies. |
| 5 Complete 2D game | Done | Menus, deployment, HUD, minimap, replays (verified bit-exact), save/load setups, 7 maps, unit-stat hot reload. Sim: 6,280 soldiers at 0.63 ms/tick. |
| 6 3D | Done | Terrain mesh, forests, water, low-poly soldiers with distance LOD, procedural animation, banners, shadows, RTS camera, 3D picking, Tab toggle. |
| 7 Polish | Partly | Done: weather and time of day, smoke, dust, rain, positional audio with crowds, reverb and layered music (`game_audio`), tutorial, 3 historical scenarios. Not done: more AI plans, sieges. |
| 8 Atmosphere | Done | Unit banners with crests, clouds, stars, exponential fog, rain, lanterns and camp fires, trampled and bloody ground, dropped weapons, smoke per gunner, 19 animation clips, farms and shrines around the map, bloom and ambient occlusion as an option, restyled interface. Not done: buildings, bridges or palisades *on* the battlefield, which would need rules in `sim_core`. |
| 9 Landmarks and looks | Done | Bridges, palisades and villages with rules of their own (ADR 8). Trees built from small boughs, undergrowth, tall grass and flowers, river banks, rice in rows. Defences that meet the blow, knockdowns, deaths by cause, dirt and faded cloth; 25 animation clips. Portraits on the unit cards, a flight over the field, photo mode. 8,000 soldiers stay under 16.6 ms a frame on an M1 Pro (`tools/perf.sh gate`). |
| 10 Room for more | Done | Timed at the size of a Retina window, which `--offscreen` had claimed without doing it, and at the landmarks too: 11 to 13 ms a frame at 3200x1800 with bloom, now on by default. Cheaper light and textures for the ground, culling only on the graphics card, distant soldiers moved every other frame. |
| 11 Land and people | Done | Folds, gullies, crags and footpaths; heaped clouds with their shadows, mist, rivers with a current; four seasons; faces, fingers, more headgear, a general with a mounted bodyguard, smoother changes between clips; smoke that hangs, spray, arrows in palisades, fences that break; villages with walls, wells, carts and gardens, furnished camps, a castle or temple in the distance. All of it only for the eye. 13 to 16 ms a frame at 3200x1800, so little room is left. |
| 12 Light and colour | Done | A lower sun and bluer, weaker shade in clear weather, contrast set apart for shadows, midtones and highlights, moonlight that shapes the field; shade between the feet of men who stand together (`contact.rs`), and an edge of sky light on soldiers. 0.1 to 0.4 ms a frame more, 16.0 ms at the slowest viewpoint of `tools/perf.sh`. |
| 13 Room by resolution | Done | The 3D view may have fewer pixels than the window, enlarged under an interface at full resolution (`resolution.rs`); presets from Low to Ultra. The time saved pays for ambient occlusion by default, and anti-aliasing now finds dark edges too: 13.2 to 15.2 ms a frame at 3200x1800. |
| 14 Closer to life | Done | Soldiers and horses sculpted from distance fields (`sculpt.py`): faces, hands, feet, muscles, hair and curved armour, at five levels of detail; fuller cedars and pines, straight thatch, clumps of grass without edges. Wooded hills around the field, soft edges between grass and earth, blades to 62 m. Thicker smoke, dust behind horses, more debris, and houses that catch fire where men fight around them, burn and fall in (`burning.rs`, only for the eye). 13.7 to 16.5 ms a frame at 3200x1800: hardly any room is left. |
| 15 Men, not models | Done | Blows that start in the hips and follow through, a fourth one, three ways to reel, blows that rebound from a parry; men limp, trudge when weary, lean into hills, look at their enemy and keep both feet on a slope. Blood, dust, water, dents, lost hats and broken flags stay with whoever got them; officers, veterans and bearers of large banners; builds from lean to stout; skirts, capes and neck cloths that sway. More of the clan's colour from afar. What the shader knows of a man is a texel of a table now (`roster.rs`), not 32 bits of a mesh tag. All only for the eye. |

Known limitations / next steps
- AI (see `docs/AI_RESULTS.md`): four plans now, fatigue discipline, reserve counterattack, timing.
  New Hard beats the old Hard 60.5% with equal armies, but not with unequal armies, and the
  Hard/Easy gap is still ≈ 65%. Next: tune the AI's parameters with `headless duel` (RL plan, phase 0).
- Reinforcement learning plan: `docs/RL_PLAN.md`.
- The AI doesn't look for a palisade to defend.
