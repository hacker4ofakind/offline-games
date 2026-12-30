<div align="center">

# 🎲 Offline Games

**Terminal games with animation, sound and bots worth beating. No network, no accounts.**

[![CI](https://github.com/hacker4ofakind/offline-games/actions/workflows/ci.yml/badge.svg)](https://github.com/hacker4ofakind/offline-games/actions/workflows/ci.yml)
![Windows and Linux](https://img.shields.io/badge/runs%20on-Windows%20%7C%20Linux-4c9be8)
[![MIT](https://img.shields.io/badge/license-MIT-58de84)](LICENSE)

<img src="docs/launcher.png" alt="The launcher: a card each for Monopoly and Yahtzee, above the shared play-session bar" width="820">

</div>

One self-contained program with a card for each game. Pick one, play, and quit back to the cards.
Everything, sounds included, is inside the exe, so you can copy it to any machine and play on a plane.

## Quick start

You need [Rust](https://rustup.rs) 1.89 or newer. On Linux, also install ALSA's headers (`libasound2-dev` on Debian and Ubuntu).

```
git clone https://github.com/hacker4ofakind/offline-games
cd offline-games
cargo run --release
```

The finished exe is `target/release/offline-games`. Use a terminal with true colour, such as Windows Terminal.
The launcher needs a window of 100 x 30 characters and Monopoly 160 x 45, so maximise it.

## The games

| | |
|---|---|
| **[Monopoly](games/monopoly/README.md)** | You against three bots with personalities that trade, bid, hold grudges and haggle. Hard judges deals by simulating the rest of the game. Badges, daily challenges, house rules and three boards. |
| **[Yahtzee](games/yahtzee/README.md)** | You against one bot. Hard plays the mathematically optimal strategy, worked out on your machine in about a second. Badges, daily challenges and a recap that shows your costliest choice. |

<div align="center">
<img src="docs/monopoly.png" alt="A Monopoly match: the board on the left, players, actions and the event log on the right" width="820">
</div>

Each game keeps its own level, XP and tokens. Winning earns XP, levels earn tokens, and tokens buy small advantages.
Losing never takes a level or XP away.

## It tells you when to stop

These games are meant for short sessions. A pomodoro timer runs across all of them: 40 minutes of play, then a
20-minute break in which nothing opens. Closing the game, or switching to another one, doesn't skip the break.
When time runs out in the middle of a match you finish your turn, and the match is saved for later.

## Adding a game

A game is a crate that implements one trait, plus one line in [`launcher/src/games.rs`](launcher/src/games.rs).
The shared [`arcade`](crates/arcade) crate brings the menus, dialogs, saves, sound, progression and timer.
[CONTRIBUTING.md](CONTRIBUTING.md) has the setup. If you work with Claude Code, the repo includes
[a skill](.claude/skills/making-offline-games/SKILL.md) on what makes these games good and how to build another.

---

A personal, non-commercial project, not affiliated with or endorsed by Hasbro. MONOPOLY and YAHTZEE are trademarks of
Hasbro. The [MIT license](LICENSE) covers this repository's code.
