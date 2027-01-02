# AI changes and measurements

## How the AI is measured

```sh
cargo run --release -p headless -- duel --a hard --b v4:hard --seeds 100            # mirror
cargo run --release -p headless -- duel --a hard --b v4:hard --seeds 100 --held-out # maps and seeds never tuned on
cargo run --release -p headless -- duel --a hard --b base:hard --seeds 60 --asym    # different armies
cargo run --release -p headless -- duel-trace --a hard --b easy --seed 3 --swap     # inspect one battle
cargo run --release -p headless -- evaluate --a hard --b v4:hard                   # everything it wasn't tuned on, 10 minutes
cargo run --release -p headless -- balance --try "; original"                       # what battles are like by other rules
AI_ABLATE=reserve,receive cargo run --release -p headless -- duel ...               # switch behaviours off
cargo run --release -p headless -- exam --a hard --b v4:hard                       # small situations, half a minute
```

- **Mirror mode:** each seed gives one map and one mix of units. South attacks;
  North defends with a little less, as the budgets allow (two thirds before the new combat balance). The battle
  is played twice, so that each AI plays both roles.
- **`--asym` mode:** the same with two different mixes.
- Before 2026-12-25 both sides had the same army and no role. The numbers below
  "What the battles showed" are from then and can't be compared with new ones.
- **Score:** a win counts 1 and a draw 0.5. The ± figure is a 95% confidence
  interval.
- **Benchmark opponents:** `base:*` is `crates/ai_baseline`, a frozen copy of the
  AI from commit 583b82a, `v2:*` is `crates/ai_baseline_v2`, from e311492, and
  `v3:*` is `crates/ai_baseline_v3`, from 100ebc1, and `v4:*` is
  `crates/ai_baseline_v4`, from ea80b67. Use `v4:hard`.
- **How to read the numbers:** with 200 battles the interval is about ±7
  points. Differences smaller than that between two separate runs are noise.
  Comparisons on the **same seeds** (with and without a behaviour, via
  `AI_ABLATE`) are paired and more sensitive.

**Everything below was measured with a time limit of 20 minutes.** It is 30 since
2026-12-27, which favours the attacker: [ADR 6](adr/0006-thirty-minutes.md).

## Horses choose their gait (2027-01-02)

How: [ADR 16](adr/0016-the-ai-chooses-a-gait-by-its-cost.md). By the rules of [ADR 15](adr/0015-horses-have-four-gaits.md),
30 minutes, 10% more for the attacker. Raw data: [`ai_data/gaits/`](ai_data/gaits).
**It makes the AI neither stronger nor weaker, as far as can be measured.** It is kept because horses then move as
horses do, not for strength.

| What | Result | Battles |
|---|---|---|
| Hard without it against Hard with it, held-out maps and seeds | 50.8% ± 3.6 | 400 |
| Normal without it against Normal with it, held-out | 51.0% ± 6.0 | 200 |
| Hard against `v4:hard`, with it and without (`AI_ABLATE=gaits`), same seeds | 50.5% and 51.5%: -1 (-7.5 to +5.5) | 200 each |
| Sieges, Hard against Hard, the attacker's wins with it and without | 83 and 77 of 150 | 150 each |
| Hard against Normal, both with it, held-out | 55.0% ± 9.5 | 100 |

- **How the horses move** (Hard against Hard): a walk 24% of the time on the move, trot 37%, canter 13%, gallop 27%.
  Without it 82, 2, 1 and 16%. They begin a fight as tired as before (44%).
- **The exam doesn't change**: it has no horsemen.
- **The first version lost its chance.** Horses who trotted round the flank were there long before the line and stopped
  waiting before it came. Now they wait as much longer as they were early.
- **How much strength is worth doesn't matter**: with 200, 400 and 600 s (`horse_strength`) Hard scored 53, 58 and 52%
  against v4, and 57% without gaits, each ± 7 to 12 on the same 60 battles.

## Sieges with buildings and dangerous fire (2027-01-01)

What changed and why: [ADR 14](adr/0014-buildings-and-fire-are-part-of-the-battle.md). Hard against Hard,
100 battles per castle on the same seeds (`headless siege --battles 100 --a hard --b hard`), time limit 30
minutes. Raw data: [`ai_data/siege/`](ai_data/siege). The attacker's wins in 100, with paired 95% intervals:

| Castle | Before | Now | Change | Now, but the AI burns no buildings |
|---|---|---|---|---|
| Fushimi | 61 | 64 | +3 ± 12 | 53 |
| Great | 35 | 35 | 0 ± 8 | 36 |
| Hill Fort | 66 | 53 | -13 ± 11 | 55 |
| All | 54% | 51% | -3 ± 6 | 48% |

- **Sieges are as even as before**, taken together. The Hill Fort became harder to take, which makes it even.
- **No gain is shown for burning buildings** (`AI_ABLATE=burning` turns it off): +3 ± 6 points for the attacker over all
  castles. Both sides do it. It stays because it makes use of the castle, not because it wins.
- **The first version of scorched earth never happened.** A garrison that falls back has no swordsmen free to
  light anything. Archers and gunners do it now, as soon as the storey looks lost. It is still rare.

## A new combat balance (2026-12-26)

What was decided and why: [ADR 5](adr/0005-slower-fights-and-weaker-missiles.md).
Raw data: [`ai_data/balance/`](ai_data/balance). **Scores in the sections below this
one are by the original rules and can't be compared with these.** To play by those:
`--rules original --attacker-more 50`.

### Tests that can be trusted

- **Held-out starts were not held out.** The exam and the laboratory seeded their
  dice so that some held-out starts were the same as those tuned on. They now use
  ChaCha8 with a purpose and a seed, and a test checks that the starts differ.
- **Intervals were too narrow** where several numbers came from one battle. Whole
  battles, or pairs on one seed, are now resampled.
- The exam prints the marks as they are beside the clamped mean, and the worst mark.
- `headless evaluate` tests on new seeds, three maps that aren't in the game, new
  mixes, other opponents, new starts and three new situations, one at a time.
- **v4 is frozen**: today's Hard, move for move (a test compares the orders).

### Choosing the balance

Screening on 40 battles per setting, then 80 to 200. The finalists played the same
200 battles (two copies of v4). ± about 7 for the attacker's wins.

| | Original | A | C | **D, chosen** | Wanted |
|---|---|---|---|---|---|
| Attacker wins | 61.5% | 49.5% | 50.5% | **45.5%** | 45 to 55%: met |
| Battles that end on time | 30% | 33.5% | 33% | **30%** | 15% at most: **missed** |
| Units that break before melee | 87% | 65% | 59% | **65.5%** | 30 to 60%: **missed** |
| Median fight in a battle | 2.0 s | 7.5 s | 11.2 s | **11.5 s** | 20 to 60 s: **missed** |
| Archers' duel | 3 s | 28 s | 49 s | **28 s** | 15 to 30 s: met |
| Sword fight, equal | 2 s | 18 s | 36 s | **36 s** | 20 to 60 s: met |
| Chances for a reserve, per battle | 4 | 21 | 25 | **22** | several: met |
| Swords beat archers | 0% | 53% | 100% | **65%** | a contest: met |
| Hard v Normal (120 battles, ± 7.9) | 73.3% | 65.0% | 65.8% | **69.2%** | not less: within the noise |

D was chosen because archers' duels and sword fights both last as long as wanted, swords
against archers is a contest, and Hard kept the largest lead over Normal of the three.

D was then played on 200 battles from seeds that had no say in the choice:

| | Original | D |
|---|---|---|
| Attacker wins | 63.5% ± 6.3 | 48.5% ± 7.0 |
| End on time | 26% | 33% |
| Units that break before melee | 87% | 69% |
| Median fight | 2.0 s | 11.2 s |
| Chances for a reserve | 4.2 | 20.7 |
| Kills by shock cavalry per 1000 points | 9.6 | 24.0 |

### Then weaker arrows and slower loading

The figures above and below in this section are from before this change; Hard has not been
measured in full since. `headless matchup`, 28 battles each, an attacker without archers and
with 10% more points, both sides led by v4 Hard. The two runs used different seeds.

| Defender's army | Won before | Won after |
|---|---|---|
| 70% bows | 3.6% ± 5.4 | 57.1% ± 17.9 |
| 70% guns | 14.3% ± 12.5 | 60.7% ± 17.9 |
| 70% both | 0% | 28.6% ± 16.1 |
| 35% both | 0% | 39.3% ± 17.9 |

In 40 battles of mixed armies the attacker won 52% ± 15 and 51% of the units broke before
melee, but **40% ended on time**, and a duel of archers takes 135 s. Walking up and charging
without any plan wins 4 to 25%. An army of 70% missiles attacking one without any wins only
18% ± 14, and 61% of those battles end on time.

### Hard under the new rules

| Match-up (held-out) | Battles | Score |
|---|---|---|
| Hard v v3 Hard | 200 | 54.0% ± 6.8: no longer clearly better |
| Hard v Normal | 120 | 61.7% ± 7.5 (72.7% ± 7.2 by the original rules: it may have shrunk) |
| Normal v Easy | 120 | 76.7% ± 7.5 |
| Hard without the judge v v4 | 200 | 50.5% ± 5.5: the judge has no measurable worth |

Against v3 in `evaluate`: new seeds 61.5% ± 7.8, new maps 78.1% ± 8.3, new mixes
65.6% ± 8.3. Exam: 88 ± 5 (v3: 74 ± 9), held-out 85 ± 6, new situations 61 ± 19.

### What didn't work

- **The ranges first proposed.** No single change within them came near the targets.
- **Raising the penalty for flank attacks** shortens frontal fights.
- **Judging the flank by where the attacking unit came from**, not by who stands
  behind each man: fights got longer, but going round the rear won even less often
  in most pairings (`rejected_flank_by_unit.txt`). Removed.
- **Refitting the forecasts**: they became more accurate, but Hard scored 46.7% ± 6.0
  against v4 with them. Dropped.
- **Still bad:** attacks in the rear often don't pay, as the unit that walks round
  comes late. Hard fails "all together or one by one" (6 ± 42) and "a long way to
  go" (-19 ± 38), and goes out to meet enemies who gather. Gunners break each other in
  2 s. Horse archers kill half as much as before.
- **The tutorial became a defeat** for a player who does what it says: 16 wins in 60. With
  three units of yari samurai more it is 55. Another unit of archers would do as well, but then
  the battle is often won before the lesson about charging (`tutorial_armies.txt`).

## Hard's tactical layer (2026-12-26)

Why it is built this way: [ADR 4](adr/0004-forecasts-and-a-tactical-layer-for-hard.md).
Raw data: [`ai_data/`](ai_data). Opponent: `v3:hard`, the AI from commit 100ebc1.

### Where it ended up

On the two maps and the seeds that nothing was tuned on:

| Match-up | Battles | Score | As attacker | As defender | Target |
|---|---|---|---|---|---|
| **Hard vs v3 Hard** | 420 | **66.0% ± 4.5** | 75.7% | 56.2% | 65%: met |
| Hard vs Normal | 150 | 72.7% ± 7.2 | 94.7% | 50.7% | (was 50.0%) |
| Normal vs Easy | 150 | 63.0% ± 7.7 | 97.3% | 28.7% | (was 67.0%; both unchanged) |
| Hard vs v2 Hard | 100 | 62.0% ± 9.6 | 60.0% | 64.0% | (was 56.0%) |

- **Hard is better than v3 in both roles**: v3 scores 43.8% attacking Hard and
  24.3% defending against it.
- The interval reaches down to 61.5%, so the true score may be a little under 65%.
- **Exam: 99, v3 has 37** (0 = naive, 100 = expert; on variations never looked at: 85 against 35). The
  scenario "all together or one by one" is still failed (−34; v3: −90).
- **Normal and Easy give exactly the same orders as before**; a test checks it.
- **Thinking takes 0.34 ms at worst** with 6,300 soldiers.
- Hard beats v2 by less than v3, above all as the attacker. Part of the gain may be particular to v3.

### What the simulation rewards

`headless lab`, 60 hand-placed fights for each line, so about ±12 points; and
`headless anatomy`, 28 battles of v3 against itself.

- **Missiles decide battles.** 90% of the attacker's units that broke, and 86% of the
  defender's, had never been in melee. Losses in melee: 2% of the army; to missiles: 18 to
  20%; while fleeing: 9% (attacker) and 29% (defender).
- **Whoever stands and shoots first wins.** One unit of archers breaks another in
  about 3 s and standing spears in 8 to 29 s. v3's attacking archers marched during
  52% of the time that they had an enemy in range, and went home with 57% of their arrows.
- **Two units shooting at the same target waste half of their arrows**: they lose
  a shoot-out that is even otherwise (0% against 48%).
- **Units come back.** An army breaks 25 to 37 times a battle, and two thirds of
  those units rally later.
- **Melee is over in 3 to 15 s.** Withdrawing a losing unit is untested: in the experiment
  it broke before it could leave, so Hard doesn't try. What matters is decided before: width ×1.5 wins 64 to 81%, ×2 only 36 to 42%;
  downhill 94 to 100%; tired (0.8) 0 to 2%; walking in instead of charging 0 to
  15%; two against one 93 to 100%.
- **Does flanking pay?** On foot into the rear, yes (88 to 94%). Into the flank,
  sometimes (46 to 79%). Coming 45 s late, less (63 to 66%). Horsemen from the flank or rear
  did worse than from the front (16 to 38%, against 54 to 62%), unless they came late while
  swordsmen held the enemy (78%). In real battles only 2 to 6% of the units that break were struck there.
- **Horsemen lose to everybody who is ready for them**: swordsmen (8%), braced
  spears (0%), archers with arrows on the string (0%).

This limits what an AI can gain by manoeuvring. If flanks and cavalry should
matter more, that is a question of combat balance, which was left alone here.

### What each skill is worth

Hard against v3 on the same battles with and without it:

| Skill (`AI_ABLATE` name) | Points | Battles | Exam | Kept? |
|---|---|---|---|---|
| Archers shoot in step, each at its own target (`fire`) | +13 | 84 | 37 → 57 | yes |
| Units that fled gather and go back together (`regroup`) | +11 | 84 | +9 with `dodge` | yes |
| The line stays out of their range until then (`dodge`) | +6 | 84 | | yes |
| Archers stop as soon as they are in range (`stand`) | +10, +2 | 84, 84 | +7 with `pursuit` | yes |
| Horsemen ride down the fleeing (`pursuit`) | +1, +6 | 84, 84 | | yes |
| Charges go by the forecast (`assault`) | +5 | 160 | | yes |
| Charges shared out by the forecast (`targets`) | −2, +2.5, +2 | 84, 120, 160 | +2 to +3 | yes |
| Defending archers go out only to enemies who have stopped | +4, +2* | 84, 120 | −1 | yes |
| Counterattacks from the position | about −2 (no clean pair) | 84 | | no |
| Counterattacks more readily (odds −0.6) | −12 in defence | 84 | | no |
| Fronts 1.4 times as wide | −2 | 84 | −10 together | no |
| Charges prefer archers | −4 | 84 | | no |
| The general keeps his rally for two shaken units | −1 | 84 | | no |
| Horsemen raid archers who are shooting | +1, −2.5 | 84, 120 | −1 | no |
| Learned judge, first version (20 s stances, both roles) | −5 | 84 | | no |
| Learned judge, 60 s stances, both roles | −8 (attack −18) | 160 | 84 → 96 | no |
| Learned judge, 60 s stances, defenders only (`judge`) | defence **+7.5** | 240 | 84 → 99 | yes |
| Looking 40 s ahead | nothing in copied battles | | | no |

\* Measured with archers who never go out at all; that cost 9 points in the exam, so now
they go out once the enemy has come no closer for 15 s.

- **Single differences of up to 10 points on 84 battles can be chance**, so a skill had to
  help on fresh seeds or in the exam as well. All runs are in
  [`experiments.csv`](ai_data/experiments.csv).
- **The numbers don't matter, again.** Changing ten of the parameters moved the score by
  0 to 4 points. New behaviour is what helped.
- **What changed in the battles:** attacking archers with an enemy in range now
  shoot 83% of the time (v3: 44%) and march 6% (v3: 52%). Hard's defenders break 13 times
  a battle, v3's 25 times.
- **The exam caught what duels hid**, and the other way round. Archers who never leave the
  position score well in duels but do nothing about an enemy who just stands
  there. Wide fronts look good in the laboratory, not in battle.

### Forecasts

`odds.rs`, against comparing `power` (men × quality), on fights that it wasn't fitted to
(`headless fights --seed 1000001`):

Fights that the model had never seen (3,000 of each):

| | Forecast | Comparing power |
|---|---|---|
| Who breaks first hand to hand | right in **89%** | 53% |
| How long a unit stands under fire (rank correlation) | **0.61** | 0.20 |
| Whether it breaks within 10 s | right in 92% | |

92% of the targets did break within 10 s, so the last line says little by itself.

### Regret: what would other orders have been worth?

`headless regret`: 70 moments for each role, copied from v3's battles; in each copy
one arm does something else for 60 s, and the armies are compared 120 s after the copy.
The best option is judged again on fresh luck.

- **v3 lost 0.10 ± 0.05 of an army per moment as the attacker, 0.12 ± 0.05 as the defender.**
- No option is good in general. Best on average: standing still for the attacker's line
  (+0.02 ± 0.03), and sending the horsemen at the archers for defenders (+0.05 ± 0.05).
- Worst: everybody charging (−0.08 and −0.13), and a defender's line charging (−0.10 ± 0.06).
  Counterattacks failed in duels as well.

### Learning from copied battles

`headless forks` copies Hard's battles and plays on with one of three stances for the whole
army (charge, shoot it out, pull back) or with none; the armies left at the end are
compared. `headless learn` grows small boosted trees from 20 facts that the general knows,
picks the settings by cross-validation, and checks the result on other battles.
Gain per decision, in % of an army:

| Way to choose | Stances of 20 s, judged after 2 min: learned on 863 moments | checked on 391 | Stances of 60 s, judged after 4 min: learned on 563 | checked on 265 |
|---|---|---|---|---|
| Always charge | −2.5 ± 1.0 | | −3.9 ± 2.3 | |
| Charge by the forecast (odds above 1) | −0.1 ± 0.3 | +0.1 ± 0.4 | −0.6 ± 1.1 | −0.2 ± 1.9 |
| Look 40 s ahead with the forecasts | −0.4 ± 1.0 | −1.0 ± 1.3 | −0.9 ± 2.1 | −2.6 ± 2.6 |
| Learned judge | +0.5 ± 0.6 | −0.2 ± 0.8 | +3.2 ± 1.9 | +1.2 ± 2.2 |

- **Short stances hardly change a battle**, so there is little to learn from them.
- **The longer version was not proven by the copies alone**, but duels did prove it, for
  defenders: 63.3% against 55.8% over 240 battles on three sets of seeds.
- **Under the judge, attackers never came to the point**: 46 of 160 battles ran out of time
  and the attack fell from 77.5% to 60%. It learned what is left after four minutes, not that
  the clock runs against the attacker. So attackers don't ask it.
- **It first won partly by leaving.** Now a defender pulls back no further than half the
  width of its line, and charges only those who come within the ground it defends anyway. That
  cost about 6 points in defence (160 battles).
- **Looking ahead failed again**, as it did in v2, this time with fitted forecasts: what it
  foresaw hardly agreed with what happened (correlation −0.08 to 0.16). Who breaks in a single fight can
  be forecast; how a whole battle goes on can't, with a model this simple. The code is in commit 45dcfa2.
- The judge that is shipped was learned from [`forks_long.csv`](ai_data/forks_long.csv):
  `headless learn --data docs/ai_data/forks_long.csv --out crates/ai/src/evaluator.txt`.
  The copies were made with `headless forks --for 60 --horizon 240` at commit 45dcfa2.

### How trustworthy is this?

- Final numbers come from seeds that had no part in any choice. The two held-out *maps* did
  occur in the development duels, with other seeds.
- The skills were chosen in duels against v3, so some of the gain may be particular to v3's habits.
- Armies are of the same kind on both sides, as in all mirror duels.

## Utility AI, manoeuvres, personalities, tuning (2026-12-25)

Why it is built this way: [ADR 3](adr/0003-utility-plans-and-htn-manoeuvres.md).

### Where it ended up

On the two maps and the seeds that nothing was tuned on, 150 battles each:

| Match-up | Score | As attacker | As defender | Target |
|---|---|---|---|---|
| Hard vs v2 Hard | 56.0% ± 8.0 | 65.3% | 46.7% | a clear win |
| Hard vs Normal | 50.0% ± 8.0 | 64.0% | 36.0% | 60%: **missed** |
| Normal vs Easy | 67.0% ± 7.5 | 97.3% | 36.7% | 60%: met |

On all maps, with fresh seeds, 200 battles each:

| Match-up | Score | As attacker | As defender |
|---|---|---|---|
| Hard vs Normal | 60.3% ± 6.8 | 80.5% | 40.0% |
| Normal vs Easy | 65.0% ± 6.6 | 98.0% | 32.0% |

- **Hard vs Normal is about 60% overall, but not on the two held-out maps.** Normal's
  defenders did march out there as often as intended (42 of 75), so it is the maps,
  chance, or both.
- **Historical battles** (Normal, 10 each, so only a rough idea): the attacker won 0
  at Nagashino, 7 at Okehazama and 5 at Sekigahara. Before, attackers won none of 60.

- **Hard is only a little stronger than v2 Hard:** 53.9% ± 3.9 over all 620
  battles of the final Hard, on both kinds of maps.
- **Personalities are equally strong**, as intended (Hard against the Balanced
  Hard, 100 battles each, ± 9.8): Aggressive 54%, Cunning 53%, Opportunistic 47%,
  Defensive 46%, Cautious 46%.

### What each part is worth

Points gained by it on the same battles (Hard vs v2 Hard, unless noted):

| Part | Effect | Kept? |
|---|---|---|
| Influence maps | +3.0 ± 8.6 | yes: costs little, and manoeuvres need it |
| Tactics for the kinds of armies | +4.0 ± 4.8 | yes |
| Manoeuvres | +2.7 ± 6.4 | yes, for variety |
| Numbers tuned with CMA-ES | +0.2 ± 6.2 on held-out battles | no |
| Looking ahead | **−15.3 ± 6.4** | no |
| No hammer and anvil for defenders | 0.0 ± 4.0 (vs Normal) | no |
| One reserve unit for defenders, not two | +1.7 ± 4.0 (vs Normal), −1.7 ± 4.0 | no |
| Impatient defenders on Easy and Normal | Hard vs Normal **+17.0 ± 8.4**, if every Normal is impatient | yes, in half of Normal's battles |

- **Hammer and anvil is nearly the only manoeuvre that happens.** Breakthrough and
  refuse-and-counterattack are rare. The feigned retreat has never lured the AI,
  which doesn't chase; people may be easier to fool.
- **Tuning found nothing.** 40 generations (about 13,000 battles, 6 hours) improved
  the score by about 4 points on the battles it was tuned on, and by nothing on
  others. Large changes to several numbers at once cost Normal only 5 ± 9 points.
- **Looking ahead made Hard worse.** It played its choices through for two minutes
  in a unit-level model (0.05 to 0.3 ms each). The forecast agreed fairly well with
  what happened (correlation 0.38 before contact, 0.70 in a fight), yet it talked
  defenders into leaving good positions: their score fell from 53% to 24%.
  Attackers gained nothing.
- **Leaving a good position is the one mistake that matters.** So that is what the
  weaker levels do. A defender on Easy always goes out to an enemy who takes long to
  come, on Normal in about half of its battles, on Hard never. When they do, they
  lose nearly always. They attack as well as before.
- **A trap in measuring:** Hard scored 36% as a defender against Normal, which
  looked like a flaw of Hard's. Normal does just as badly against Hard. Compare
  roles with the other AI's score in the same role.

### If the levels should differ more

Better decisions change little between armies of these sizes. What would certainly
work is a bigger army for the harder levels, or making every defender on Normal
impatient (which would bring Normal close to Easy again). Both are questions of
game design.

## Attacker and defender (2026-12-25)

Since battles have a time limit, the AI plays a role
([why the attacker's army is bigger](adr/0002-the-attacker-gets-a-bigger-army.md)).
98 battles each, budget 5,000 (7,500 for the attacker), all maps:

| Match-up | Score | As attacker | As defender |
|---|---|---|---|
| Hard vs Hard | | 48.0% ± 9.9 | 52.0% |
| Normal vs Normal | | 46.9% ± 9.9 | 53.1% |
| Easy vs Easy | | 35.7% ± 9.5 | 64.3% |
| Hard vs Hard, fog | | 53.1% ± 9.9 | 46.9% |
| Normal vs Normal, fog | | 57.1% ± 9.8 | 42.9% |
| Hard vs old Hard | **84.7% ± 7.2** | 85.7% | 83.7% |
| Normal vs old Normal | **78.6% ± 8.2** | 81.6% | 75.5% |
| Easy vs old Easy | **81.6% ± 7.7** | 75.5% | 87.8% |
| Hard vs Easy | 57.1% ± 9.8 | 51.0% | 63.3% |

- The old AI doesn't know about roles or the clock, which is much of the reason
  it loses.
- **The difficulties are still close together.** Hard beats Easy only a little.
- **The attacker wins when it arrives together.** What helped: gather 220 m away,
  rest, walk up in one dressed line, charge only the last 45 m, each unit against
  the enemy straight ahead, with the general close behind. More or better
  shooting first did not.
- **On River Crossing the attacker won 0 of 24** until two faults in the movement
  rules were fixed: a unit's marching point could stop for good over deep water,
  and men beside a ford walked up to the deep water and stayed there.
- **In fog** the attacker could stop in front of horsemen it saw, unaware of the
  foot soldiers behind them. In 2 of 42 battles nobody ever fought.
- **The historical battles favour the defender:** the attacker won none of 60
  (Normal, 20 each), and 5 of 60 with the roles turned off. Their armies are not
  adjusted for the roles.

## What the battles showed

Tracing battles with `duel-trace` turned up problems that mattered more than
the ones first suspected:

1. **Battles that never ended.**
   - Seed 14: one army was down to its general and one horse-archer unit
     stuck at the map edge, so the battle ran to the 40-minute limit.
   - 9 to 11 of every 80 battles ended in a draw this way.
2. **Winning battles thrown away.** Seed 3: Hard had broken 9 of the enemy's
   13 units while losing 1 of its own. It then chased the routers across the
   field with exhausted infantry (fatigue 1.0) into the enemy's untouched
   archers, and lost.
3. **Forests were a minor issue.** Route-finding already costs forest at
   1.43× open ground. Infantry spent about 5% of its marching time in woods.

## Changes (2026-11-30)

| Change | Who | Effect (measured) |
|---|---|---|
| **Sim rule:** an army whose unbroken units hold under 10% of its soldiers has lost | both sides (sim) | Draws 11 → 1 per 80 battles; average battle 18 → 13 min |
| Exhausted infantry rests instead of pursuing; no running when tired | Normal, Hard | Largest single gain: Hard vs old Hard 50% → 59% (mirror, 80 battles) |
| Infantry doesn't chase cavalry or the general | Normal, Hard | Part of the line above |
| Retreats aimed at least 40 m inside the map | all | Fixes units stuck at the edge |
| Formation slots moved out of forest | Normal, Hard | Forest time about 5% → 3–4%; no measurable effect on wins |
| **Plan: Missile defence** (arrows shoot from behind the line) | Normal, Hard | As an opening plan it *lost* (47.8% of 46 battles). Now used only on first sight of an enemy with clearly fewer missiles: neutral to slightly positive |
| **Plan: Refuse a flank** (echelon against superior enemy horse) | Hard | Rarely triggers; no measurable effect |
| **Reserve counterattack:** 2 reserve units in large armies, swinging into the flank of enemies locked in melee | Hard | +2.5 points mirror, −1.9 asymmetric: neutral |
| **Timing:** when the enemy marches at us, stop and let them come | Hard | Same seeds: vs Easy 67.5% → 71.7%; vs old Hard 60.0% → 62.5% |

## Final numbers (all changes on)

| Match-up | Before (commit 583b82a) | After |
|---|---|---|
| Hard vs old Hard, mirror (200 battles) | 50% | **60.5% ± 6.8** |
| Hard vs old Hard, different armies (240 battles) | 50% | 50.8% ± 6.3 |
| Hard vs Easy, mirror (200 battles) | 61.9% ± 9.9 | 65.5% ± 6.5 |
| Normal vs Easy, mirror (200 battles) | 54.4% ± 10.2 | 65.5% ± 6.5 |
| Hard vs Normal, mirror (200 battles) | 48.8% ± 10.3 | 51.2% ± 6.9 |
| Easy vs old Easy (160 battles) | 50% | 51.2% ± 7.5 (Easy kept as it was) |
| Draws by time limit | ~12% | ~1% |

## Honest summary

- **Better than before:** with equal armies, the new Hard clearly beats the
  old Hard. Battles end decisively. Units no longer get stuck or chase
  hopelessly.
- **Not better with unequal armies:** army composition decides most of those
  battles, and the new behaviours don't change that.
- **The Hard/Easy gap has not widened:** about 65%, the same as before. Normal
  gained the most because it got the fatigue discipline, so Normal and Hard
  now play about equally. Hard-only features (bigger reserve, refused flank,
  timing) add little on top.

## Ideas for next time

(From 2026-11-30. All three have been tried since: see the top section.)

- **Tune the numbers instead of adding rules.** Rest threshold, engage
  distance, the contact timer before engaging, reserve size and cavalry cycle
  timings are all hand-set. A black-box optimiser driven by `duel` (phase 0
  of `docs/RL_PLAN.md`) is the most promising way to widen the gap.
- **Separate the difficulties deliberately.** Either give Normal fewer of the
  Hard behaviours or make Easy's mistakes larger. That is a design choice for
  you: should Normal be weaker, or should Hard get stronger?
- **Composition-aware tactics** for unequal armies, for example archer-heavy
  armies kiting shock armies. This is where the asymmetric score could move.
