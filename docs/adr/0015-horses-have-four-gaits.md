# 15. Horses have four gaits, and a charge needs the gallop

Date: 2027-01-01. Status: accepted.

## Context

Horsemen could walk or run. Running cost them about as much per metre as walking, so there was never a reason not
to gallop everywhere. They were at full speed in less than a second, and the trot and the canter that the renderer
knows only flashed by.

## Decision

- **Walk, trot, canter, gallop.** `trot_speed` and `canter_speed` are fields of a unit in `units.ron`, beside
  `walk_speed` and `run_speed`, which stay as they were. Men on foot only walk and run.
- **Slower gaits save strength.** A walk rests horses, a trot costs little, and a gallop costs about twice as much per
  metre as a canter. The numbers are `horse_*` in the `rules` of `units.ron`.
- **Horses gather speed**, 3 m/s each second, so that they pass through the gaits and need a run-up.
- **Only a gallop has the force of a charge.** Horsemen sent to attack at a trot or a canter break into a gallop by
  themselves 60 m before the enemy. Those sent at a walk stay at a walk, as before.
- **Tired horses drop a gait at a time.** At 92% fatigue they canter at most, at 97% they trot.
- **A gait is a wrapper around an order** (`Command::AtGait`), like `Queue`, and `SetGait` changes that of the orders
  in progress. The `run` in the orders stays: old replays and the frozen `ai_baseline*` crates use it.

## Consequences

- Without these fields everything is as it was: replays carry their own units file, and play as they were fought.
- The AI still only walks and gallops its horses, which now costs it more. It is to choose gaits next.
- A player who gallops all the way arrives with tired horses.
