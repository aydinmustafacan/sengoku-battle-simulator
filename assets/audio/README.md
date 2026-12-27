# Battlefield audio

Every sound the game plays from a file. `crates/game_audio/src/assets.rs` lists them all,
with the category each belongs to and how loud it is; a test fails if a file is missing,
can't be decoded or is never played. The suffix `_01`, `_02`... numbers variations, of which the
game picks one at random: add the new file to the list.

| Folder | What | Made by |
|---|---|---|
| `combat/` | one-shot weapon sounds; the volleys stand for mass fire | AI-generated |
| `movement/` | loops of marching, running and galloping | AI-generated; `_wet_` adds splashes (`build_ambience.py`) |
| `feedback/` | one cue per action of the player, however many units it concerns | AI-generated |
| `signals/` | a horagai call and a taiko strike | AI-generated |
| `voices/` | the soldiers' answers, in Japanese | `tools/audio/build_voices.py`, a speech model |
| `ambience/` | 20 s loops of places, weather and the battle from afar | `tools/audio/build_ambience.py`, synthesised |
| `music/` | a loop for each state of the battle, and an accent for charges | `tools/audio/build_music.py`, synthesised around the recorded taiko and horagai |

Formats: 16-bit WAV or Ogg Vorbis, mono or stereo, any sample rate. Sounds that belong
to a place on the field are reduced to nearly a point, so their own stereo matters little.
The five battle loops (approach, skirmish, melee, losing, routing) must keep the same tempo
and length, because the game fades between them in step.

A few simple cues have no file: `crates/game_audio/src/synthesis.rs` computes them.

## What the voices say

| File | Line | Meaning |
|---|---|---|
| `ack_select_01..03` | はい！ / おう！ / お呼びで！ | Yes! / Aye! / You called? |
| `ack_move_01..02` | 進め！ / 承知した！ | Forward! / Understood! |
| `ack_attack_01..02` | かかれ！ / 討ち取れ！ | At them! / Strike them down! |
| `ack_charge_01` | 突撃！ | Charge! |
| `ack_halt_01` | 止まれ！ | Halt! |
| `ack_formation_01` | 並べ！ | Line up! |
| `rally_01` | 怯むな！持ちこたえろ！ | Don't falter! Hold on! |
| `general_lost_01` | 大将が討たれた！ | The general has been slain! |
| `enemy_flees_01` | 敵が逃げるぞ！ | The enemy is fleeing! |
| `victory_01` | えい、えい、おう！ | the victory cheer |
