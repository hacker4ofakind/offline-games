# CLAUDE.md

Offline terminal games in Rust (ratatui, crossterm, rodio), one Cargo workspace.

| Path | What it is |
|---|---|
| `crates/arcade` | Everything shared. `app.rs` has the `Game`, `Screen` and `Save` traits and the shell that runs them; `ui/` the drawing; `progress.rs` XP and tokens; `pomodoro.rs` the shared timer; `badges.rs` and `daily.rs` what every game awards; `testing.rs` headless helpers |
| `games/<name>` | One game: a library exporting its `Game` type, and a `main.rs` that runs it alone |
| `launcher` | The `offline-games` exe. `src/games.rs` is the list of cards |

Commands, debug variables and the rules for changes are in [CONTRIBUTING.md](CONTRIBUTING.md).

- Before building or extending a game, use the `making-offline-games` skill in `.claude/skills/`.
- Monopoly has its own [CLAUDE.md](games/monopoly/CLAUDE.md) for its engine and bots.
- **Never run a release exe, or a debug one without `OFFLINE_GAMES_DATA_DIR`, to test something**: it writes the player's real saves and break timer. Tests use `App::with_save`, which touches no files.
- To check a layout, run the game's walkthrough and read the dump. To check colours, set `SHOTS_OUT` and look at the SVGs.
- Ctrl+C does nothing, on purpose. The way out is the menu's last entry.
- Breaks can't be skipped. Anything that would let a restart, another game or a setting get around the timer is a bug.
