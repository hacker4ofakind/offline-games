# Contributing

## Setup

Rust 1.89 or newer (`rustup update`). On Linux, also `libasound2-dev`.

| Command | What it does |
|---|---|
| `cargo run --release` | The launcher with every game |
| `cargo run --release -p yahtzee` | One game on its own |
| `cargo fmt --all` | Format |
| `cargo clippy --workspace --all-targets` | Lint: keep it at zero warnings |
| `cargo test --workspace` | Unit tests, and the launcher end to end in a pseudo-terminal |
| `cargo test -p monopoly snapshots -- --ignored` | Walks through every screen (2 minutes); writes `snapshots.txt` |
| `cargo test --release -p monopoly -- --ignored --nocapture --skip snapshots` | Bot strength (a few minutes) |

Two variables work with the walkthroughs: `SNAPSHOT_OUT=<file>` puts the text somewhere else, and `SHOTS_OUT=<folder>`
also saves every screen as an SVG, colours included.

## Trying it without touching your saves

The games write to your real save folder (`%LOCALAPPDATA%`, or `~/.local/share`). While developing, use a **debug**
build with these set:

- `OFFLINE_GAMES_DATA_DIR=<folder>` keeps saves and the pomodoro there instead.
- `OFFLINE_GAMES_FAST_TIMERS=1` makes every timer run 60 times faster.

Release builds ignore both, so neither can be used to skip a break.

## Adding a game

Follow [building.md](.claude/skills/making-offline-games/references/building.md): it lists the files, the trait to
implement and the mistakes already made once. Then add the game to `launcher/Cargo.toml`, `launcher/src/games.rs`,
the smoke test in `launcher/tests/smoke.rs`, the `package` lists in `.github/workflows/ci.yml`, and the table in the README.

## Rules

- **Old saves must load.** New saved fields need `#[serde(default)]`; never rename a field or a `data_dir`.
- **Every feature comes with tests**: rules and money as unit tests, screens in the game's walkthrough.
- **Code used by two games goes in `crates/arcade`.** Code used by one stays in that game.
- **Tunable numbers live in `config.rs`** (or `arcade::tuning` when all games share them).

## Changes

Open a pull request against `main`. CI runs clippy, the tests on Windows and Linux, a release build and all the
walkthroughs; the `ci` check must pass. Changes to docs only skip the builds. Bot strength runs nightly.
