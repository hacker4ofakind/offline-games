# Terminal Yahtzee

You play against an Easy, Medium or Hard bot and earn XP and tokens. Part of
[Offline Games](../../README.md); to run it without the launcher:

```
cargo run --release -p yahtzee
```

It needs a terminal window of at least **100 x 30** characters (the Windows
Terminal default of 120 x 30 fits).

## Rules

* 5 dice, 3 rolls per turn, 13 rounds; you always go first.
* Left section: Ones..Sixes. 63+ points there gives a 35 point bonus.
* Right section: 3 of a kind, 4 of a kind (sum of all dice), House (25),
  Small straight (30), Big straight (40), Yahtzee (50), Any (sum).

## Progression

| Difficulty | Bot average | XP for a win           |
|------------|-------------|------------------------|
| Easy       | ~174        | 25 + 0.25 x margin     |
| Medium     | ~218        | 50 + 0.5 x margin      |
| Hard       | ~246        | 100 + 1 x margin       |

Losing gives 0 XP and never takes anything away. Level L -> L+1 needs
`round(100 x L^1.4)` XP, and reaching level L gives `5 + 2L` tokens.

Tokens: `T` buys a 4th roll (once per turn). If you spend your last token, on
your next turn only you may press `W` to wait 5 minutes for a free 4th roll,
once per match. The wait blocks everything and survives restarts.

Shop: Double XP for 20 minutes of real time (30 tokens), and "+10 minutes of
play" (100 tokens, offered when a play session ends).

## The Hard bot

Hard plays the mathematically optimal solitaire strategy. On first launch
it solves the whole game with dynamic programming (every combination of used
boxes x left-section total, every hold over all three rolls; about a second
on a modern CPU) and caches the table. On its final turn it switches from
maximising points to maximising its chance of beating your final score.

## Files

Save data lives in `%LOCALAPPDATA%\TerminalYahtzee\`:
`save.json` (profile, stats, timers, unfinished match) and
`hard_bot_strategy.bin` (the cached strategy table, regenerated if deleted).
