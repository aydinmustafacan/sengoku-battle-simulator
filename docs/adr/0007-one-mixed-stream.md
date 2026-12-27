# 7. The game mixes its own sound and hands Bevy one stream

Date: 2026-12-27. Status: accepted.

## Context

A battle makes thousands of sounds a second, and the player should hear a few dozen: from the right side,
duller with distance, following the camera while they play, and quieter when something important happens.
Bevy's audio plays one entity per sound. A playing one can only change its volume, speed and a mild
stereo position; it can't be muffled, it decodes its file again for every voice, and nothing keeps the sum
from clipping.

## Decision

- `game_audio` has its own mixer (`mixer.rs`): a fixed budget of voices per category, each with gain, side,
  muffling and speed that glide while it plays, and a limiter on the sum. Bevy plays the result as one
  endless sound, so it still owns the device.
- The simulation doesn't know about sound. The game reads its events and state after each frame's ticks.
  Where the events say too little (only a few of the blows are reported), the sound reads the state, as
  the renderer does, instead of changing the simulation.
- The player hears only what he could know: unseen enemies march silently, and the music doesn't give
  them away.
- Horns and drums have two voices of their own beside the planned 48, so 50 in all.

## Consequences

- The mix can be captured to a file in step with the game's clock (`--audio-capture`), which makes sound
  testable: a script always gives the same recording.
- All 50 voices cost about 1% of a core (M1 Pro, release build), and no measurable frame time.
- Two buffers of 5 ms are added to the device's own delay.
- Effects such as echo would have to be written here. If much more is needed, an audio engine such as
  Kira can take the mixer's place behind `AudioEngine`.
