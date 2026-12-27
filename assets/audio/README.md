# Battlefield audio

These original AI-generated sound effects are stereo 48 kHz, 16-bit PCM WAV files.
They are staged for review. The game still uses its procedural sounds.

- `combat/` contains one-shot weapon sounds. Use a volley in place of triggering one sound per soldier for mass fire.
- `movement/` contains full-file loops. Infantry march lasts 8.04 seconds. Infantry run and cavalry charge each last 10 seconds.
- `feedback/` contains the five selection and six command cues in Batch 2.
- `signals/` contains a horagai conch call and a single taiko strike.

The `_01` suffix identifies the first variation. The approved recordings are
`matchlock_fire_01`, `katana_clash_01` and `infantry_march_loop_01`.
Batch 1 added twelve combat, movement and signal clips. The matchlock volley layers staggered
copies of the approved single shot over the generated volley. The movement
loops use crossfades at their boundaries.

## Player feedback (Batch 2)

Play one cue per player action, even when the selection includes multiple units.
These cues are intended for centered playback independent of camera distance.

| File | Cue |
|---|---|
| `select_infantry_01.wav` | Layered armour rattle |
| `select_archers_01.wav` | Bowstring tension |
| `select_cavalry_01.wav` | Horse snort and reins |
| `select_matchlocks_01.wav` | Mechanical click |
| `select_general_01.wav` | Resonant ceremonial drum |
| `order_move_01.wav` | Synchronized steps |
| `order_attack_01.wav` | Short sword clash |
| `order_charge_01.wav` | Sword draw and wordless battle cry |
| `order_halt_01.wav` | Muted drum strike |
| `order_formation_01.wav` | Equipment shifting into line |
| `order_invalid_01.wav` | Wooden knock |
