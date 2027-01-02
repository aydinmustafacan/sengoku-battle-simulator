# 16. The AI weighs time against strength to choose a gait

Date: 2027-01-02. Status: accepted. Builds on [15](0015-horses-have-four-gaits.md).

## Context

Since horses have four gaits, an AI that only walks and gallops them wastes their strength on the way to a charge, and
walks its hammer round the flank so slowly that the chance is often gone.

## Decision

- **One place decides** (`crates/ai/src/commander/gait.rs`), after all the layers have given their orders. These still
  only say whether to run, so none of them has to know about gaits.
- **Every gait has a cost in seconds**: the time the way takes, times how urgent it is, plus the strength it uses,
  which counts for more the more tired the horses are. The cheapest wins, if it saves at least 2 s.
- **Urgency comes from the errand and from visible threats**: low to go and wait somewhere (they trot at most), then
  round the flank or up to a charge, in pursuit, and highest away from an enemy close by. Arrows add to it.
- **The last 60 m of a charge are always at the gallop**, as in ADR 15.
- **Only enemies that the side knows of count**, as everywhere in the AI.
- **If only the gait changes, only that is ordered** (`SetGait`): the same order again would form the unit up anew.
- **Normal and Hard do it, Easy doesn't.** The frozen `ai_baseline*` crates walk and gallop as before.

## Consequences

- Horses arrive at the flank long before the line, which walks. They wait for it that much longer.
- `AI_ABLATE=gaits` switches it off for everybody, the parameter `gait_gain 1000` for one side of a duel.
- What it is worth is in [AI_RESULTS](../AI_RESULTS.md).
