# 6. Battles last at most 30 minutes

Date: 2026-12-27. Status: accepted. Replaces the 20 minutes in
[record 1](0001-time-limit-and-battle-roles.md); its other rules still hold.

## Context

Since fights are slower ([record 5](0005-slower-fights-and-weaker-missiles.md)), about a third of the
battles between Hard generals ended on time instead of being decided. In the fog of the mountain pass
the attacker needed 22 minutes, so a play-test failed.

## Decision

The limit is 30 minutes, in custom battles and in the historical ones, which have none of their own.
The tutorial still has no limit.

## Consequences

The same 100 battles of Hard against itself (raw data in [`ai_data/time_limit/`](../ai_data/time_limit)):

| | 20 minutes | 30 minutes | 30 minutes, equal armies |
|---|---|---|---|
| Attacker wins | 53% ± 10 | **80% ± 8** | 45% ± 10 |
| End on time | 32% | **7%** | 12% |
| Average length | 18 min | 22 min | 23 min |

- Far fewer battles are left undecided.
- **The attacker is now favoured**: record 5 wanted 45 to 55%. He still gets 10% more to spend
  (`ATTACKER_MORE`). Without that the balance would be back, but it hasn't been changed or tested further.
- The learned judge of Hard's defenders was trained on 20-minute battles. It reads the share of the time
  that is left, so it now sees the same share later. `v4:*` does too, as it takes the limit from `sim_core`.
- Measurements from before this record were made with 20 minutes and can't be compared with new ones.
- Replays store their limit and play back as before.
