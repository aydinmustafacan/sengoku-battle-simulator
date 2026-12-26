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
