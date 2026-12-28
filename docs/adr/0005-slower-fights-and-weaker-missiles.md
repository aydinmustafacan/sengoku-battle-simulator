# 5. Slower fights, weaker missiles, and only 10% more for the attacker

Date: 2026-12-26. Status: accepted. Replaces the share in [record 2](0002-the-attacker-gets-a-bigger-army.md)
(50% more); its reasons still hold.

## Context

By the first balance most battles were over before anybody fought hand to hand: 85% of the units that
broke had never been in melee, one archer unit broke another in 3 s, and a fight between swordsmen
lasted 2 s. No plan has an effect in so little time. Swordsmen who charged archers of half their price
always lost.

Seven settings were screened one at a time, then widened and combined: about 4,000 battles, all in
[AI_RESULTS.md](../AI_RESULTS.md#a-new-combat-balance-2026-12-26).

- **Small changes do nothing.** Halving any one of them left the median fight under 4 s.
- **Longer fights favour the attacker**, who then won 77% with 50% more men.
- A higher penalty for flank attacks *shortens* frontal fights, because lines wrap around each other.

## Decision

- The settings are `CombatRules`, written in `assets/data/units.ron` beside the units:
  `missile_lethality` 0.28, `missile_morale` 0.5, `melee_lethality` 0.12, `melee_morale` 0.4,
  `cavalry_charge` 2.5; `flank_morale` and `rally_time` stay at 1.
- They scale the *chance* to wound, not the damage. Damage would work in steps, as a man falls after a
  whole number of hits.
- A unit file without rules means the original ones, and a replay carries its unit file. So old replays
  are played back as they were fought.
- The attacker may spend 10% more instead of 50% (`ATTACKER_MORE`), and has 22 units at most.
- The AI's forecasts read the rules. `ai_baseline_v4` was frozen after that change, so it isn't
  misinformed under any balance.

### Amended after playing it

An attacker without archers still won 0 to 14% against an army with 70% missiles. So:

- `arrow_lethality` 0.6: arrows wound less often than bullets, as armour stops them sooner.
- `steady_fire` 1: men on foot stand still to shoot and to reload. Before, those running to their
  places shot, and everybody reloaded on the march. Horse archers still shoot from the saddle.
- Reloading takes 28 s for matchlocks (was 15), 10 s and 8 s for bows (6 and 5), 6 s on horseback (4).
  These are estimates of what can be kept up, not taken from a source.

The attacker without archers now wins 57% against bows, 61% against guns and 29% against both (28
battles each, about ± 17). Price: about 40% of the battles end on time, and one unit of archers takes
two minutes to break another. The figures below are from before this change.

### Amended 2026-12-28

- `cavalry_shove` 2.2: riders throw the men they hit about 2.8 m instead of 1.3 m at most. Men killed
  by the impact fall where they stood. Over 40 battles the attacker won 68% ± 14, against 65% ± 15 without it.

## Consequences

- Archers' duels last about 28 s and sword fights 36 s; a reserve could help in time about 20 times a
  battle, up from 4. The attacker wins 48.5% ± 7.
- **Not reached:** 66 to 69% of the units still break before melee (wanted: 30 to 60%), most of them
  archers. The median fight of one unit in battle is 11 s, and a third of the battles between
  Hard generals end on time, about as many as before.
- **Hard has lost some of its edge**: 54% against v3 instead of 66%. Its skills were made for the old rules.
- Gunners still break each other in 2 s: the noise of a volley does it, not the wounds.
- The player has three more units in the tutorial, or following its steps would lose.
- After changing the rules, run `headless balance`, `exam` and the play-tests: right answers can change
  with the rules, and one of the exam's did.
