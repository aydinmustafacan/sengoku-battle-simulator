# Raw data behind AI_RESULTS.md

From 2026-12-26 unless it says otherwise. Everything outside `balance/` and `time_limit/` is by the original rules (`--rules original --attacker-more 50`).
Commands are described in the main README.

| Files | What |
|---|---|
| lab.csv, lab.txt | `headless lab`: hand-placed fights |
| routs_v3.csv, anatomy_*.txt | `headless anatomy`: every rout and why (v3 v v3); summaries for v3 and the new Hard |
| exam_* | `headless exam`: marks per scenario, and every fight |
| regret_v3* | `headless regret`: other orders at 140 moments of v3's battles |
| forks_train, forks_test, learn.txt | copied battles, stances of 20 s, and what was learned from them (with the look ahead, commit 45dcfa2) |
| forks_long.csv, learn_long.txt | the same with stances of 60 s, judged after 240 s; the shipped judge comes from here. Battles from 70000 on were the check |
| experiments.csv | every duel that decided about a skill, failures included |
| final.txt | the final duels on held-out maps and seeds |
| balance/1 to 4 | `headless balance`: settings one at a time, wider ranges (small fights only), combinations |
| balance/5 to 9 | candidates by army size, why attackers win, finalists, and the choice on seeds that had no say in it. In 5 to 7, `defenders` is the defender's army as a share of the attacker's |
| balance/rejected_flank_by_unit.txt | front, flank and rear by a rule that was tried and removed |
| balance/tutorial_armies.txt | the tutorial's orders on 60 seeds, by both armies; Y yari ashigaru, B archers, C cavalry, S yari samurai, K katana samurai |
| balance/matchup_*.txt | an army without archers against missile armies, before and after arrows were weakened and loading slowed |
| balance/chosen_* | exam, duels, evaluation, anatomy, laboratory and forecasts by the chosen rules |
| time_limit/ | 2026-12-27: `headless duel`, Hard against itself with 20 and with 30 minutes, and with 30 and equal armies |
| siege/ | 2027-01-01: `headless siege --battles 100 --a hard --b hard`, before and after buildings and fire counted, and after with `AI_ABLATE=burning` |
| gaits/ | 2027-01-02, today's rules: `headless duel --seeds 200 --seed 9001 --held-out --list` (100 seeds for Normal, 50 for Hard against Normal), `*` is the side with `--params` `gait_gain 1000`; `hard_on_v_v4` and `hard_off_v_v4`: `--b v4:hard --seeds 100 --list` without and with `AI_ABLATE=gaits`; `siege_*`: `headless siege --battles 50 --a hard --b hard` |
