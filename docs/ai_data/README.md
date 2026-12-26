# Raw data behind AI_RESULTS.md

All from 2026-12-26. Commands are described in the main README.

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
