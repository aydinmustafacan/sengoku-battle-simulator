# 10. Battles at sea are a game of their own beside the land battles

Date: 2026-12-28. Status: accepted.

## Context

Naval battles have little in common with field battles. On land the unit is a company of up to 120 men in
ranks on a heightmap; its rules are about ground, formations, flanks and routs. At sea it is a ship: a rigid
body with a course, a hull, a fire on board and a deck with its own small melee. Teaching `sim_core` both
would have put an "if at sea" into most of its systems, and into its replays and four frozen AIs.

What the two do share is everything around the rules: the menu, the camera, the clock, the sky, soldiers'
models, smoke, the mixer.

## Decision

- **Rules of their own.** `naval_core` (state, tick, orders, replays) and `naval_ai` (the admiral) stand
  beside `sim_core` and `ai`, and neither pair knows the other. What is no rule of either (the length of a
  tick, noise, vectors, weather and seasons) moved to `sim_base`. All are plain Rust without Bevy.
- **Crates by what they do, as on land.** `naval_session` steps the battle and takes the player's orders,
  `naval_render` draws it, `naval_audio` plays it, `naval_ui` has its menu page and HUD. Only `naval_ui`
  knows the AI: it picks the admirals and hands them to the session.
- **The shared crates offer a stage, not a battle.** `game_render::stage` holds light, sky, camera and
  post-processing, `game_ui::common` the parts of a HUD that any battle has, `game_audio` the mixer and
  the orchestra. The naval crates use those; `game_core`, `game_render`, `game_ui` and `game_audio` know
  nothing of ships.
- **States instead of a trait.** `AppState::NavalBattle` and `NavalResults` stand beside `Battle` and
  `Results`. There is no `Battle` trait over both sessions: their few common words (tick, winner, pause)
  mean too little to be worth the generics in every system.
- **The sea is flat in the rules.** Waves are drawn, and ships ride them on the screen only. The rules know
  how rough the sea is, which spoils aim.
- **Men who fight are simulated one by one, on the deck's own coordinates; rowers are a number.** A deck is
  a small plan with ladders and shields; men change decks when ships are tied together.
- **Every ship takes orders by herself, boats too.** Groups exist only in the player's hand.
- **No troops between land and sea.** A battle is one or the other.

CI checks the directions of these dependencies.

## Consequences

- Land battles are what they were: their play-tests end in the same states.
- Some things exist twice, such as command logs, replays and the order queue. Each is short, and
  they can now change separately.
- The wiki covers only the land battles so far.
- `game_devtools` knows both sessions, so that one script format tests both.
