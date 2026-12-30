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

## Badges

Each badge pays its tokens once. Wins, Yahtzees and bonuses from before there
were badges count.

| Badge | How | Tokens |
|---|---|---|
| Rookie, Contender, Elite | Beat Easy, Medium, Hard | 2, 4, 8 |
| Photo Finish | Beat Hard by 5 points or fewer | 5 |
| Landslide | Beat Hard by 75 or more | 6 |
| Wire to Wire | Beat Hard, ahead after every round | 5 |
| Comeback | Beat Hard after being 40 or more behind | 6 |
| Purist | Beat Hard without a 4th roll | 3 |
| Lopsided | Beat Hard without the left section bonus | 4 |
| Natural | A Yahtzee with the first roll of a turn | 8 |
| Double Take | Yahtzees in two turns of one match | 5 |
| 320 Club | Score 320 or more | 8 |
| Clean Sheet | No 0 in any box, and no 4th roll | 4 |
| Overflow | 75 or more in the left section, bonus not counted | 5 |
| Buzzer Beater | Score a Yahtzee in round 13 | 6 |
| Veteran I-III | 10, 50, 150 wins | 3, 8, 15 |
| Hot Hand I-III | 5, 25, 100 Yahtzees | 2, 5, 10 |
| Bookkeeper I-III | 10, 50, 150 left section bonuses | 2, 5, 10 |
| Regular I-III | 5, 25, 100 dailies completed | 2, 5, 10 |
| Champion I-III | 1, 10, 50 dailies won | 2, 6, 12 |

## Daily challenge

A match against Hard in its own save slot, with a twist for each weekday:

| Day | Twist |
|---|---|
| Monday | Bonus rush: the left section bonus is 100 |
| Tuesday | Headwind: the bot starts 30 points ahead |
| Wednesday | Half-finished: you both start in round 5 with the same four boxes filled |
| Thursday | Short hands: two rolls a turn |
| Friday | Double Friday: one box of the right section counts double |
| Saturday | Left first: the left section has to be full before the right one opens |
| Sunday | Free rolls: you get four rolls, the bot three |

You get three attempts a day, each with its own fixed dice, and only the last
one counts. It pays 1 token, one more or less per 20 points you finish ahead or
behind (0 to 4), plus one per day in a row (up to 3), when you press Complete or
when the day ends. No XP, 4th rolls for tokens or match badges.

## The recap

After a match, a few lines tell your best turn, the box choice that cost you
most, when the lead changed for good, and what your 4th rolls were worth. The
values come from the strategy table below, so "worth 7 more points" means over
the rest of the match.

## The Hard bot

Hard plays the mathematically optimal solitaire strategy. On first launch
it solves the whole game with dynamic programming (every combination of used
boxes x left-section total, every hold over all three rolls; about a second
on a modern CPU) and caches the table. On its final turn it switches from
maximising points to maximising its chance of beating your final score.
For a daily whose twist changes the rules, it solves the game again with them.

## Files

Save data lives in `%LOCALAPPDATA%\TerminalYahtzee\`:
`save.json` (profile, stats, badges, settings, timers, unfinished matches) and
`hard_bot_strategy.bin` (the cached strategy table, regenerated if deleted).
