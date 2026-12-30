# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

Offline terminal Monopoly (Rust, ratatui + crossterm, rodio, rayon), you vs three bots. It is a sibling of `../yatzy-opus-5-5` (Terminal Yahtzee) and deliberately mirrors its structure and feel; never edit the Yahtzee project from here. The binary is `monopoly.exe` (`[[bin]] name = "monopoly"`). Local git only, no remote.

## Commands

```
cargo build --release                      # target\release\monopoly.exe (needs a 160x45+ terminal)
cargo clippy --all-targets                 # keep it at zero warnings
cargo test                                 # unit tests (rules, timers, profile/XP, saves, bot trading)
cargo test haggling_meets                  # a single test, by name substring
cargo test --release -- --ignored --nocapture --skip snapshots   # Markov table + Hard > Medium > Easy (prints win counts)
SNAPSHOT_OUT=snap.txt cargo test snapshots -- --ignored          # headless walkthrough of every screen (~70 s)
```

- The dev profile uses `opt-level = 2` because Monte Carlo rollouts are too slow unoptimised.
- In debug builds, `MONOPOLY_FAST_TIMERS=1` makes every timer 60x faster (release builds ignore it).
- The snapshot test writes `snapshots.txt` (gitignored): text dumps of each screen through ratatui's `TestBackend`. It is the way to check layouts without a real terminal; read the dumps after UI changes. It runs real time against the bot worker thread, so its helpers must call `app.update()` before checking "idle" and must answer bot requests (`play_until_your_turn`), or it gets flaky.
- Don't launch the real exe for testing: it writes the user's real `%LOCALAPPDATA%\TerminalMonopoly\save.json` and the shared `%LOCALAPPDATA%\OfflineGames\pomodoro.json`. Tests use `App::with_save(save, false)`, which disables persistence and the shared file.

## Architecture

**Engine (`src/game/`)**: pure state, no UI or time. `Game` always rests at a decision point. `actor()` says who must decide (a pending trade's recipient, the auction bidder, the debtor, or the current player), and `apply(who, Action)` performs one decision and runs every automatic step after it (moves, rent, cards, payments) up to the next decision. Payments go through a `queue` plus an `After` continuation. A payment either settles, stops at `Phase::Pay` (the human may skip it with a token), or stops at `Phase::Debt`. With `record` on, every step pushes `(Event, View)`: the event plus a snapshot of the board right after it. All randomness uses the serialisable `game::rng::Rng`, so a save reloads with the same dice.

**Match (`match_state.rs`)**: wraps `Game` with the difficulty and lineup, the event log (stored as `Event`s and rendered with the *current* board's names), the 5-minute token-wait start time, and the XP from bankrupting bots. Seat 0 is always the human (`game::HUMAN`); bots are seats 1-3 (Amber, Jade, Rose).

**Game screen (`src/screens/game/`)**: the engine runs ahead instantly. The screen drains events into a step queue and plays each step as an animation, rendering from the step's `View`, so the board always shows a consistent moment. Durations come from `duration()`, scaled by bot speed or fast-forward for bot turns. Bots decide on a worker thread (`worker.rs`, one `Brain` per seat) and only act once the animations are idle. Your actions go through `GameScreen::act`, which also does the token and item bookkeeping on the profile. The engine's `game.tokens` mirrors `profile.tokens` every frame. Sub-modes: property view, trade editor, pause; the auction and offer overlays draw in the board centre.

**Bots (`src/bot/`)**: `decide(brain, game, me) -> Action`, with `fallback()` as the always-legal safety net.
- **Markov table** (`markov.rs`): landing probabilities.
- **Fast policy** (`fast.rs`): used inside rollouts.
- **Rollouts** (`rollout.rs`): rayon Monte Carlo that plays every variant on the same seeds.
- **Trading** goes through the shared helpers in `common.rs`:
  - `trade_gain` is a portfolio value that moves one-for-one with cash.
  - `make_fair` prices a bot's own offers.
  - `haggle` is the accept-at-break-even / counter-with-a-shrinking-margin / tolerance-once-haggling rule all bots use.
  - Hard feeds `haggle` an MC-fitted break-even that it remembers per deal (`haggle_memo`).

  Keep trade answers deterministic: the same offer must get the same answer.

**App (`app.rs`)**: screen state machine, modals, toasts, autosave, pomodoro. The pomodoro (`pomodoro.rs`, copied from Yahtzee) is a locked read-modify-write of the shared JSON file; keep its fields compatible with Yahtzee. A play session may only end where `Screen::can_end_session` allows. In a match that is a turn boundary: the start of your next turn, or straight after your own turn if time ran out during it, or any boundary while spectating after bankruptcy.

**UI (`src/ui/`)**: draws directly into ratatui `Buffer` cells (`put`, `panel`, `bar`, `bigtext`). `ui/board.rs` holds `BoardLayout::fit`, which grows the board with the terminal, and the cell drawing. All glyphs must be single-width.

## Conventions

- Every tunable number lives in `src/config.rs` (rules, XP, shop prices, skins, animation timings, bot parameters).
- Sounds are embedded at build time by `build.rs` from `assets/sounds/<name>.{wav,mp3,ogg,flac}`; a missing file is just silent. Adding a sound means updating `build.rs` `SOUND_NAMES`, the `Sfx` enum in `sound.rs`, and `assets/sounds/README.md`.
- New fields in saved structs (`Game`, `Rules`, `Profile`, …) need `#[serde(default)]` so existing saves still load. A save that fails to parse is renamed `*.corrupt.json` and the player starts over.
- Ctrl+C must do nothing. The only way out is Save & exit, then Quit from the main menu.
- Log lines for the human use second-person verbs: `log.rs` conjugates the first verb after "You".
