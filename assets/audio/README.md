# Battlefield audio

These original AI-generated sound effects are stereo 48 kHz, 16-bit PCM WAV files.
They are staged for review. The game still uses its procedural sounds.

- `combat/` contains one-shot weapon sounds. Use a volley in place of triggering one sound per soldier for mass fire.
- `movement/` contains full-file loops. Infantry march lasts 8.04 seconds. Infantry run and cavalry charge each last 10 seconds.
- `signals/` contains a horagai conch call and a single taiko strike.

The `_01` suffix identifies the first variation. The approved recordings are
`matchlock_fire_01`, `katana_clash_01` and `infantry_march_loop_01`.
The remaining twelve clips form Batch 1. The matchlock volley layers staggered
copies of the approved single shot over the generated volley. The movement
loops use crossfades at their boundaries.
